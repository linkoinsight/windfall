//! From what is known to what is seen: the state of a request, a question, an answer or a trouble as the leaf shows it, in the person's language.
//! Nothing in here changes anything.
use crate::flow::{Act, Closed, How, Ms, Question as Asks, Request, Seen, Who};
use wf_base::json::Json;
use wf_base::text::one_line;
use wf_brain::Why;
use wf_ui::{Button, Card, Face, Question, Sign, Step};
use wf_words::Words;
use wf_work::Shown;

/// The longest that is one line with a sign; what is longer is a card.
const LINE: usize = 70;
/// A question goes away after a minute. The flow ends it, and the leaf only counts: so it counts a little longer.
const COUNTS: f32 = 61.0;
/// So many of the things that cannot be undone are named.
const MOST_NAMED: usize = 8;

pub fn button(id: impl Into<String>, text: String) -> Button { Button { id: id.into(), text, is_first: false } }
fn first(b: Button) -> Button { Button { is_first: true, ..b } }
pub fn line(sign: Sign, text: String) -> Face { Face::Line { sign, text, button: None, seconds: 0.0 } }
pub fn line_with(sign: Sign, text: String, b: Button, seconds: f32) -> Face { Face::Line { sign, text, button: Some(first(b)), seconds } }

// ---- what is done

fn with_more(w: &Words, t: String, s: &Shown) -> String { if s.more == 0 { t } else { format!("{t} {}", w.say("count.more", &[("n", &s.more.to_string())])) } }
/// What goes on now.
pub fn doing(w: &Words, s: &Shown) -> String { if s.act.is_empty() { s.on.clone() } else { with_more(w, w.say(&format!("act.{}", s.act), &[("x", &s.on)]), s) } }
/// The same when it has been seen to be done. None for what only looks and waits.
pub fn done(w: &Words, s: &Shown) -> Option<String> {
    if s.act.is_empty() { return Some(s.on.clone()).filter(|t| !t.trim().is_empty()); }
    let key = format!("act.{}.done", s.act);
    w.has(&key).then(|| with_more(w, w.say(&key, &[("x", &s.on)]), s))
}
fn step(w: &Words, a: &Act) -> Option<Step> {
    Some(match a.seen { Seen::Yes => Step { text: done(w, &a.shown)?, sign: Sign::Done }, Seen::Unknown => Step { text: done(w, &a.shown)?, sign: Sign::Unsure }, Seen::Nothing => Step { text: w.say("act.stuck", &[("x", &doing(w, &a.shown))]), sign: Sign::Trouble } })
}
/// These use the person's own screen: whoever watches had better leave the mouse alone.
pub fn is_on_screen(s: &Shown) -> bool { matches!(s.act.as_str(), "press" | "set" | "write" | "scroll" | "draw" | "show") }

/// So long it is still said that their screen is being used, and what was done last stands there: what comes and goes with every step is only unrest.
pub const KEEPS_HANDS: Ms = 10_000;
pub const KEEPS_STEP: Ms = 1_500;

pub fn working(w: &Words, r: &Request, at: Ms) -> Face {
    let turn = if r.has_screen(at) { w.say("leaf.turn.ours", &[]) } else { String::new() };
    let now = r.shows.as_ref().or(r.was.as_ref().filter(|x| at < x.1 + KEEPS_STEP).map(|x| &x.0)).map(|s| doing(w, s)).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| w.say(if r.acts.is_empty() { "leaf.thinking" } else { "leaf.working" }, &[]));
    // Twelve times the same is one line. How often is said where it matters: two presses of "Delete" are not one.
    let mut all: Vec<(Step, usize)> = Vec::new();
    for (a, s) in r.acts.iter().rev().filter_map(|a| Some((a, step(w, a)?))) {
        if let Some((_, n)) = all.last_mut().filter(|(d, _)| d.text == s.text && d.sign == s.sign) { if a.shown.act != "scroll" { *n += 1; } continue; }
        if all.len() == 4 { break; }
        all.push((s, 1));
    }
    let done = all.into_iter().rev().map(|(s, n)| if n > 1 { Step { text: format!("{} ×{n}", s.text), ..s } } else { s }).collect();
    Face::Working { doing: now, done, remark: one_line(&r.remark, 200), whose_turn: turn }
}

// ---- questions

/// What stands on a question's two buttons: also what a spoken answer is held against.
pub fn answers(w: &Words, q: &Asks) -> (String, String) {
    let say = |k: &str, v: &[(&str, &str)]| w.say(k, v);
    match q.asked.what.as_str() { "gate" => (q.asked.question().yes(say), w.say("no", &[])), _ => (String::new(), String::new()) }
}
/// `hears`: somebody listens, so that it can be told what to say.
pub fn question(w: &Words, id: &str, q: &Asks, hears: bool) -> Face {
    let say = |k: &str, v: &[(&str, &str)]| w.say(k, v);
    if q.asked.what == "ask" {
        // An open question: words, or one of those that are offered.
        let choices = q.asked.with.get("choices").list();
        let buttons = choices.iter().enumerate().map(|(i, c)| Button { id: format!("{id}:{i}"), text: one_line(c.text(), 60), is_first: i == 0 }).collect();
        return Face::Card(Card { title: String::new(), text: q.asked.with.get("question").text().into(), buttons, picture: None, seconds: COUNTS, reply: Some(w.say("line.reply", &[])) });
    }
    let g = q.asked.question();
    let mut more = Vec::new();
    if g.may_all { more.push(button(format!("{id}:all"), w.say("all", &[]))); }
    Face::Question(Question {
        title: g.title(say), about: g.shows.clone(), note: g.note(say), yes: button(format!("{id}:yes"), g.yes(say)), no: button(format!("{id}:no"), w.say("no", &[])), more,
        is_serious: g.needs_press || matches!(g.reason.as_str(), "money" | "gone"), picture: None, hint: match q.number { _ if !hears => String::new(), Some(n) => w.say("question.say.number", &[("n", &n.to_string())]), None if q.press => String::new(), None => w.say("question.say", &[]) },
        seconds: if g.waits { f32::INFINITY } else { COUNTS }, is_exact: matches!(g.kind.as_str(), "command" | "own.execute" | "registry" | "open") || g.kind.starts_with("file."), at: q.asked.at(),
    })
}
/// What a press on one of a question's buttons answers.
pub fn reply_of(q: &Asks, button: &str) -> Json {
    if q.asked.what == "ask" && let Some(c) = button.parse::<usize>().ok().and_then(|i| q.asked.with.get("choices").list().get(i)) { return c.clone(); }
    Json::Str(button.into())
}

// ---- answers

/// Who is asked, as far as the leaf has to know.
#[derive(Debug, Clone, Default)]
pub struct Mind { pub id: String, pub name: String, /** Another one that is here and signed in: its id and its name. */ pub other: Option<(String, String)>, /** When a used-up plan gives more: "14:30". */ pub until: Option<String> }

/// Something was done, and not only looked at.
pub fn is_acted(c: &Closed) -> bool { c.acts.iter().any(|a| !matches!(a.shown.act.as_str(), "get" | "read" | "look" | "wait")) }
/// What is said about a request that is over; None when there is nothing to say. `is_kept`: something of it can be taken back. `only_tells`: nothing was
/// done, by the person's own setting.
pub fn closed(w: &Words, c: &Closed, m: &Mind, is_kept: bool, only_tells: bool) -> Option<Face> {
    let undo = || is_kept.then(|| button(format!("undo:{}", c.request), w.say("button.undo", &[])));
    Some(match c.how {
        How::Replaced => return None,
        How::Well | How::Unsure => {
            if only_tells && !c.acts.is_empty() {
                let list: Vec<String> = c.acts.iter().map(|a| format!("- {}", doing(w, &a.shown))).collect();
                return Some(Face::Card(Card { text: format!("{}\n\n{}", w.say("leaf.would", &[]), list.join("\n")), ..Card::default() }));
            }
            let answer = c.answer.trim();
            // What was done is known, and a tick is enough. An answer is news: no tick, and time to read it.
            let only_answers = !answer.is_empty() && !is_acted(c);
            let answer = if answer.is_empty() { c.acts.iter().rev().find_map(|a| done(w, &a.shown)).unwrap_or_else(|| w.say("leaf.done", &[])) } else { answer.to_string() };
            let sign = if c.how == How::Unsure { Sign::Unsure } else if only_answers { Sign::None } else { Sign::Done };
            let asks = answer.ends_with(['?', '？', '\u{37e}']);
            if !asks && !answer.contains('\n') && !answer.contains("://") && answer.chars().count() <= LINE {
                let text = if c.how == How::Unsure { w.say("leaf.unsure", &[("x", answer.trim_end_matches('.'))]) } else { answer };
                return Some(match undo() { Some(b) => line_with(sign, text, b, 0.0), None => line(sign, text) });
            }
            let text = if c.how == How::Unsure { format!("{answer}\n\n{}", w.say("leaf.unsure", &[("x", &w.say("leaf.done", &[]))])) } else { answer };
            Face::Card(Card { title: if c.words.who == Who::Person { one_line(&c.words.text, 90) } else { String::new() }, text, buttons: undo().into_iter().collect(), picture: None, seconds: 0.0, reply: asks.then(|| w.say("line.reply", &[])) })
        }
        How::Stopped if c.words.who == Who::Later => return None,
        How::Stopped if c.acts.is_empty() && c.first_ms.is_none() => line(Sign::None, w.say("leaf.stopped", &[])),
        How::Stopped => line_with(Sign::Paused, w.say("leaf.stopped", &[]), undo().unwrap_or_else(|| button("go_on", w.say("button.go_on", &[]))), 12.0),
        How::TookOver => line_with(Sign::Paused, w.say("leaf.took_over", &[]), button("go_on", w.say("button.go_on", &[])), 12.0),
        How::Fell => line_with(Sign::Trouble, w.say("leaf.failed", &[]), button("go_on", w.say("button.again", &[])), 20.0),
        How::NoAssistant(why) => trouble(w, why, m),
    })
}

/// Why nobody could think about it, with the one button that helps.
pub fn trouble(w: &Words, why: Why, m: &Mind) -> Face {
    let n = [("name", m.name.as_str())];
    let again = || button("go_on", w.say("button.again", &[]));
    let (text, b) = match why {
        Why::NotThere if m.id.is_empty() => (w.say("brain.none", &[]), button("connect", w.say("button.connect", &[]))),
        Why::NotThere => (w.say("brain.missing", &n), button("window:ai", w.say("button.other", &[]))),
        Why::SignedOut => (w.say("brain.signed_out", &n), button(format!("sign_in_anew:{}", m.id), w.say("button.sign_in", &[]))),
        Why::PlanUsedUp => {
            let text = match &m.until { Some(t) => w.say("brain.used_up.until", &[("name", &m.name), ("time", t)]), None => w.say("brain.used_up", &n) };
            (text, match &m.other { Some((id, name)) => button(format!("use:{id}"), w.say("button.go_on_with", &[("name", name)])), None => button("window:ai", w.say("button.other", &[])) })
        }
        Why::Offline => (w.say("brain.offline", &n), again()),
        Why::Busy => (w.say("brain.busy", &n), again()),
        Why::TooLong => (w.say("brain.too_long", &n), button("afresh", w.say("tray.afresh", &[]))),
        Why::Refused => return line(Sign::Trouble, w.say("brain.refused", &n)),
        Why::Other => (w.say("brain.failed", &n), again()),
    };
    line_with(Sign::Trouble, text, b, 30.0)
}

/// What was done on the screen, each once and as they are told of it.
pub fn on_the_screen(w: &Words, all: &[Shown]) -> Vec<String> { let mut out: Vec<String> = Vec::new(); for t in all.iter().filter_map(|s| done(w, s)) { if !out.contains(&t) { out.push(t); } } out }
/// What came of taking something back. `again` is the request, when what is left may go once more. `stays`: what was done on the screen and nobody can take back.
pub fn undone(w: &Words, back: usize, not: &[wf_work::Left], stays: &[Shown], again: Option<&str>) -> Face {
    let count = |why: &[&str]| not.iter().filter(|l| why.contains(&l.why.as_str())).count();
    let (newer, open, other) = (count(&["newer"]), count(&["open"]), count(&["other", "later"]));
    let n = |k: &str, n: usize| w.say(k, &[("n", &n.to_string())]);
    let stays = on_the_screen(w, stays);
    if not.is_empty() && stays.is_empty() { return if back == 0 { line(Sign::Trouble, w.say("undo.nothing", &[])) } else { line(Sign::Undone, w.say("undo.done", &[])) }; }
    let mut t = if back > 0 { vec![n("undo.files", back)] } else { Vec::new() };
    if newer > 0 { t.push(n("undo.changed", newer)); }
    if open > 0 {
        t.push(n("undo.open", open));
        let which: Vec<String> = not.iter().filter(|l| l.why == "open" && !l.what.is_empty()).take(5).map(|l| if l.by.is_empty() { l.what.clone() } else { format!("{} ({})", l.what, l.by) }).collect();
        t.push(which.join("\n"));
    }
    // Which drive to connect, each once.
    let mut away: Vec<&str> = not.iter().filter(|l| l.why == "away").map(|l| l.by.as_str()).collect();
    away.sort_unstable();
    away.dedup();
    for d in away { t.push(w.say("undo.away", &[("name", d)])); }
    // What is new and may be all there is of something that is gone stays where it is, and they are told where that is.
    let only: Vec<&str> = not.iter().filter(|l| l.why == "only").map(|l| l.what.as_str()).collect();
    if other > 0 { t.push(w.say("undo.program", &[])); }
    if !only.is_empty() { t.push(only.iter().take(5).map(|s| w.say("undo.only", &[("file", s)])).chain((only.len() > 5).then(|| w.say("count.more", &[("n", &(only.len() - 5).to_string())]))).collect::<Vec<_>>().join("\n")); }
    // A document that is left as it is, and where it lies as it was before.
    let beside: Vec<&wf_work::Left> = not.iter().filter(|l| l.why.starts_with("beside.")).collect();
    for l in &beside { t.push(w.say(if l.why == "beside.newer" { "undo.beside.newer" } else { "undo.beside" }, &[("file", &l.what)])); }
    if !stays.is_empty() {
        let more = stays.len().saturating_sub(MOST_NAMED);
        let mut l: Vec<String> = std::iter::once(w.say("undo.screen", &[])).chain(stays.into_iter().take(MOST_NAMED).map(|s| format!("- {s}"))).collect();
        if more > 0 { l.push(w.say("count.more", &[("n", &more.to_string())])); }
        t.push(l.join("\n"));
    }
    // One is opened, of several the folder in which they lie; and so for one that would run.
    let opens = match &beside[..] { [] => None, [l] if !wf_safe::runs_when_opened(&l.what) => Some(l.what.clone()), [l, ..] => std::path::Path::new(&l.what).parent().map(|p| p.display().to_string()) };
    let buttons = again.map(|r| button(format!("undo:{r}"), w.say("button.again", &[]))).into_iter().chain(opens.map(|p| button(format!("open:{p}"), w.say("button.open", &[])))).collect();
    Face::Card(Card { text: t.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n"), buttons, ..Card::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::Words as Said;
    use wf_work::Asked;

    fn w() -> Words { Words::of("en") }
    fn act(a: &str, on: &str, seen: Seen) -> Act { Act { what: String::new(), seen, shown: Shown::new(a, on) } }
    fn over(how: How, answer: &str, acts: Vec<Act>) -> Closed { Closed { request: "r1".into(), words: Said { text: "make it dark".into(), ..Said::default() }, how, answer: answer.into(), acts, parts: vec![], scripts: vec![], can_undo: true, reflex: None, first_ms: Some(5), all_ms: 9 } }
    fn text(f: Option<Face>) -> String { match f { Some(Face::Line { text, button, .. }) => format!("{text}{}", button.map_or(String::new(), |b| format!(" [{}={}]", b.text, b.id))), Some(Face::Card(c)) => format!("{}|{}|{}|{:?}", c.title, c.text, c.buttons.iter().map(|b| b.id.as_str()).collect::<Vec<_>>().join(","), c.reply), f => format!("{f:?}") } }

    #[test]
    fn short_is_a_line_and_long_is_a_card() {
        let m = Mind::default();
        assert_eq!(text(closed(&w(), &over(How::Well, "Dark mode is on.", vec![]), &m, true, false)), "Dark mode is on. [Undo=undo:r1]");
        assert_eq!(text(closed(&w(), &over(How::Unsure, "Dark mode is on.", vec![]), &m, false, false)), "Dark mode is on. Check that it worked.");
        assert_eq!(text(closed(&w(), &over(How::Well, "", vec![act("open", "Paint", Seen::Yes), act("wait", "x", Seen::Yes)]), &m, false, false)), "Opened Paint");
        assert_eq!(text(closed(&w(), &over(How::Well, "One\nTwo", vec![]), &m, false, false)), "make it dark|One\nTwo||None");
        assert!(text(closed(&w(), &over(How::Well, "Shall I?", vec![]), &m, false, false)).ends_with("Some(\"Write an answer\")"));
        assert!(closed(&w(), &over(How::Replaced, "", vec![]), &m, false, false).is_none());
        assert!(text(closed(&w(), &over(How::Well, "", vec![act("remove", "a.txt", Seen::Unknown)]), &m, false, true)).contains("- Removing a.txt"));
    }
    #[test]
    fn every_trouble_has_a_way_on() {
        let m = Mind { id: "claude".into(), name: "Claude".into(), other: Some(("codex".into(), "Codex".into())), until: Some("14:30".into()) };
        for why in [Why::NotThere, Why::SignedOut, Why::PlanUsedUp, Why::Offline, Why::Busy, Why::TooLong, Why::Other] { let Face::Line { text, button: Some(b), .. } = trouble(&w(), why, &m) else { panic!("{why:?}") }; assert!(text.contains("Claude") && !b.id.is_empty() && !text.contains('{'), "{text}"); }
        assert!(matches!(trouble(&w(), Why::NotThere, &Mind::default()), Face::Line { button: Some(b), .. } if b.id == "connect"));
    }
    #[test]
    fn a_question_says_what_it_is_about() {
        let g = wf_safe::Question { kind: "press.send".into(), fill: vec![("name".into(), "Send".into()), ("window".into(), "Outlook".into())], shows: vec!["To: Eva".into()], reason: "leaves".into(), why: "why.sends".into(), needs_press: false, may_all: true, waits: false };
        let q = Asks::pretend(Asked::gate(&g, Some(wf_base::shape::Rect::new(1, 2, 3, 4))));
        let Face::Question(f) = question(&w(), "q0:1", &q, true) else { panic!() };
        assert_eq!((f.title.as_str(), f.yes.text.as_str(), f.yes.id.as_str(), f.more.len(), f.at.map(|r| r.w)), ("Press “Send” in Outlook?", "Press it", "q0:1:yes", 1, Some(3)));
        assert_eq!(f.about, ["To: Eva"]);
        let q = Asks::pretend(Asked { what: "ask".into(), with: wf_base::obj! { "question": "Which?", "choices": Json::List(vec![Json::Str("A".into()), Json::Str("B".into())]) } });
        assert_eq!(reply_of(&q, "1").text(), "B");
        assert!(matches!(question(&w(), "q0:1", &q, true), Face::Card(c) if c.buttons.len() == 2 && c.reply.is_some()));
    }
    #[test]
    fn what_came_back_is_counted() {
        let l = |why: &str| wf_work::Left { by: "Excel".into(), ..wf_work::Left::new("x", why) };
        assert!(matches!(undone(&w(), 3, &[], &[], None), Face::Line { sign: Sign::Undone, .. }));
        assert!(matches!(undone(&w(), 0, &[], &[], None), Face::Line { sign: Sign::Trouble, .. }));
        let Face::Card(c) = undone(&w(), 2, &[l("newer"), l("open"), l("open")], &[], Some("r1")) else { panic!() };
        assert!(c.text.contains("Put back: 2 files.") && c.text.contains("1 file has been changed") && c.text.contains("2 files are open") && c.text.contains("x (Excel)") && c.buttons[0].id == "undo:r1", "{}", c.text);
        // The large file that a command moved to a stick is not taken away there.
        let Face::Card(c) = undone(&w(), 0, &[l("other"), wf_work::Left::new(r"E:\Backup\Holiday.mp4", "only")], &[], None) else { panic!() };
        assert!(c.text.ends_with("E:\\Backup\\Holiday.mp4 stays where it is, for it may be the only copy."), "{}", c.text);
    }
    #[test]
    fn a_file_that_lies_beside_can_be_opened_from_the_card() {
        let beside = |p: &str| wf_work::Left::new(p, "beside.newer");
        let ids = |not: &[wf_work::Left], again| { let Face::Card(c) = undone(&w(), 1, not, &[], again) else { panic!() }; c.buttons.iter().map(|b| format!("{}={}", b.text, b.id)).collect::<Vec<_>>() };
        assert_eq!(ids(&[beside(r"C:\a\plan (earlier).docx")], None), [r"Open=open:C:\a\plan (earlier).docx"]);
        // Of several their folder, and of a program too: nobody asked for it to be run.
        assert_eq!(ids(&[beside(r"C:\a\x (earlier).txt"), beside(r"C:\a\y (earlier).txt")], None), [r"Open=open:C:\a"]);
        assert_eq!(ids(&[beside(r"C:\a\setup (earlier).exe")], None), [r"Open=open:C:\a"]);
        // Trying again comes first where that is something to do.
        assert_eq!(ids(&[beside(r"C:\a\plan (earlier).docx"), wf_work::Left::away("b.txt", r"E:\b.txt")], Some("r1")), ["Try again=undo:r1", r"Open=open:C:\a\plan (earlier).docx"]);
    }
    #[test]
    fn a_drive_that_is_away_is_named_once() {
        let l = |p: &str| wf_work::Left::away("x", p);
        let Face::Card(c) = undone(&w(), 0, &[l(r"E:\a.txt"), l(r"E:\b.txt"), l(r"\\nas\home\c.txt")], &[], Some("r1")) else { panic!() };
        assert_eq!(c.text.matches("The drive E: is not connected. Connect it and undo again.").count(), 1, "{}", c.text);
        assert!(c.text.contains(r"\\nas\home") && !c.text.contains("could not undo") && c.buttons[0].id == "undo:r1", "{}", c.text);
    }
    #[test]
    fn what_stays_on_the_screen_is_named() {
        let s = |a: &str, on: &str| Shown::new(a, on);
        let Face::Card(c) = undone(&w(), 1, &[], &[s("draw", ""), s("press", "ctrl+v"), s("press", "ctrl+v")], None) else { panic!() };
        assert!(c.text.starts_with("Put back: 1 file.") && c.text.contains("cannot be undone:\n- Finished drawing\n- ") && c.text.matches("ctrl+v").count() == 1, "{}", c.text);
        // A long list is cut, and says so.
        let many: Vec<Shown> = (0..12).map(|i| s("press", &format!("key {i}"))).collect();
        let Face::Card(c) = undone(&w(), 0, &[], &many, None) else { panic!() };
        assert!(c.text.lines().count() == 10 && c.text.ends_with("and 4 more"), "{}", c.text);
    }
}
