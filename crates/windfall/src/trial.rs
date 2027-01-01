//! Only when Windfall runs as a trial (`WINDFALL_TRIAL`, on a test PC): what a person would write and press comes from a file, and what they would see
//! and hear goes into another, so that whole tasks can be tried and timed. The real one has neither.
use crate::app::Happens;
use crate::body::{Body, Real};
use std::io::Write;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use wf_base::files;
use wf_base::json::Json;
use wf_hands::Shortcuts;
use wf_ui::{Did, Face, Looks, Pane, Ring, TrayItem};
use wf_voice::{Listen, Ways};

/// `say.txt` in the trial's folder, put there whole: a line is a request; "!press <id>" a button of what is shown; "!stop"; "!quit".
pub fn listen(to: Sender<Happens>) {
    std::thread::spawn(move || {
        let (file, mine) = (files::home().join("say.txt"), files::home().join("say.now"));
        loop {
            std::thread::sleep(Duration::from_millis(20));
            if std::fs::rename(&file, &mine).is_err() { continue; }
            let heard = now();
            for l in std::fs::read_to_string(&mine).unwrap_or_default().trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()) {
                put(&[("at", Json::Num(heard)), ("what", s("heard")), ("text", s(l))]);
                let h = match l.split_once(' ').unwrap_or((l, "")) {
                    ("!press", id) => Happens::Did(Did::Button(id.into())), ("!stop", _) => Happens::Did(Did::Stop), ("!close", _) => Happens::Did(Did::Close), ("!quit", _) => Happens::Quit,
                    _ => Happens::Did(Did::Wrote(l.replace("\\n", "\n"))),
                };
                if to.send(h).is_err() { return; }
            }
        }
    });
}

/// The time by the clock of the computer, in ms, so that two programs can be compared.
fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64) }
fn put(all: &[(&str, Json)]) {
    let all = Json::Map(all.iter().map(|(k, v)| (k.to_string(), v.clone())).collect());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(files::home().join("seen.jsonl")) { let _ = f.write_all(format!("{all}\n").as_bytes()); }
}
pub struct Watched { real: Real, from: Instant }
impl Watched {
    pub fn new(real: Real) -> Watched { Watched { real, from: Instant::now() } }
    fn told(&self, what: &str, more: &[(&str, Json)]) {
        let mut all = vec![("ms", Json::Num(self.from.elapsed().as_millis() as f64)), ("at", Json::Num(now())), ("what", s(what))];
        all.extend(more.iter().map(|(k, v)| (*k, v.clone())));
        put(&all);
    }
}
fn s(t: &str) -> Json { Json::Str(t.into()) }
impl Body for Watched {
    fn show(&self, f: Face) {
        match &f {
            Face::Rest => self.told("rest", &[]),
            Face::Listening { text, .. } => self.told("listening", &[("text", s(text))]),
            Face::Working { doing, done, remark, whose_turn } => self.told("working", &[("doing", s(doing)), ("done", Json::Num(done.len() as f64)), ("remark", s(remark)), ("turn", s(whose_turn))]),
            Face::Line { sign, text, button, .. } => self.told("line", &[("sign", s(&format!("{sign:?}"))), ("text", s(text)), ("button", s(button.as_ref().map_or("", |b| &b.id)))]),
            Face::Card(c) => self.told("card", &[("title", s(&c.title)), ("text", s(&c.text)), ("buttons", Json::List(c.buttons.iter().map(|b| s(&b.id)).collect())), ("asks", Json::Bool(c.reply.is_some()))]),
            Face::Question(q) => self.told("question", &[("title", s(&q.title)), ("about", Json::List(q.about.iter().map(|a| s(a)).collect())), ("note", s(&q.note)), ("yes", s(&q.yes.id)), ("no", s(&q.no.id)), ("serious", Json::Bool(q.is_serious))]),
        }
        self.real.show(f)
    }
    fn withdraw(&self, id: &str) { self.told("withdraw", &[("id", s(id))]); self.real.withdraw(id) }
    fn remind(&self) { self.told("remind", &[]); self.real.remind() }
    fn put_away(&self) { self.real.put_away() }
    fn level(&self, v: f32) { self.real.level(v) }
    fn looks(&self, l: Looks) { self.real.looks(l) }
    fn write_line(&self, hint: &str, earlier: Vec<String>) { self.real.write_line(hint, earlier) }
    fn rings(&self, r: Vec<Ring>) { self.told("rings", &[("n", Json::Num(r.len() as f64))]); self.real.rings(r) }
    fn point(&self, x: i32, y: i32) { self.told("point", &[]); self.real.point(x, y) }
    fn window(&self, panes: Vec<Pane>, open: &str) { self.told("window", &[("open", s(open))]); self.real.window(panes, open) }
    fn tray(&self, tip: &str, items: Vec<TrayItem>) { self.told("tray", &[("text", s(tip))]); self.real.tray(tip, items) }
    fn own_windows(&self) -> Vec<isize> { self.real.own_windows() }
    fn hears(&self, w: Ways) { self.real.hears(w) }
    fn listen(&self, l: Listen) { self.real.listen(l) }
    fn discard(&self) { self.real.discard() }
    fn say(&self, piece: &str, language: Option<&str>, is_last: bool) { self.told("say", &[("text", s(piece))]); self.real.say(piece, language, is_last) }
    fn hush(&self) { self.real.hush() }
    fn likely(&self, names: Vec<String>) { self.real.likely(names) }
    fn shortcuts(&self, s: Shortcuts) { self.real.shortcuts(s) }
    fn idle(&self) -> Duration { self.real.idle() }
    fn open(&self, what: &str) { self.real.open(what) }
    fn ring_out(&self) { self.real.ring_out() }
    fn end(&self) { self.real.end() }
}
