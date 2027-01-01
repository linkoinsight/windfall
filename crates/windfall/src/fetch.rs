//! What comes over the net for Windfall itself: what it needs to hear and speak the chosen languages, and new versions. And the first minute, which
//! hangs on both. All of it goes on beside, and goes on again by itself where it broke off.
use crate::app::{App, Begun, Happens};
use crate::faces::{button, line, line_with};
use crate::panes::percent;
use std::path::PathBuf;
use std::time::Duration;
use wf_base::{log, stop::Stop};
use wf_setup::{Here, New};
use wf_ui::{Button, Card, Face, Sign};
use wf_voice::What;

/// Where the word about new versions lies, as in 0.17.
const AT: &str = "https://github.com/linkoinsight/windfall/releases/latest/download";
const HOUR: u64 = 3_600_000;

#[derive(Default)]
pub struct Fetched {
    /// How far the languages have come, while they do.
    pub voices: Option<f32>, /** Nobody has asked for anything since Windows started us: it is fetched without a word. */ pub is_quiet: bool, stop: Option<Stop>, /** Counts the tries, so that an old one says nothing about a new one. */ round: u64, falls: u32, /** What the disk was short of when it last came to nothing. */ lacks: Option<u64>,
    /** They want to hear and speak: then it is fetched whatever it costs. */ is_asked_for: bool, /** Another answer to what the connection costs, in a test. */ costs: Option<fn() -> bool>,
    pub new: Option<New>, /** Lies ready to be put in place. */ ready: Option<(New, PathBuf)>, gets_new: bool, /** It was left out because the connection costs: the next quarter of an hour looks again. */ was_costly: bool, /** They have pressed for it, and it waits until what is being taken back is back. */ pub is_wanted: bool,
    looks_at: u64, voices_at: Option<u64>, /** Something else that is told stands there until then. */ told_until: u64,
}

#[cfg(test)]
impl Fetched {
    /// How often it was asked for what the languages need.
    pub fn asked(&self) -> u64 { self.round }
    /// Nothing is ever due.
    pub fn never() -> Fetched { Fetched { looks_at: u64::MAX, costs: Some(|| false), ..Fetched::default() } }
    /// The same, on a connection that is paid for by the megabyte.
    pub fn costly() -> Fetched { Fetched { costs: Some(|| true), ..Fetched::never() } }
    /// When it looks again by itself.
    pub fn again(&self) -> Option<u64> { self.voices_at }
    /// The last try came to nothing.
    pub fn fell() -> Fetched { Fetched { falls: 1, ..Fetched::never() } }
    /// A new version lies ready.
    pub fn with_a_new_one() -> Fetched { Fetched { ready: Some((New { version: "9.9.9".into(), channel: String::new(), from: String::new(), bytes: 0, sum: String::new() }, PathBuf::new())), ..Fetched::never() } }
}

// ---- to hear and to speak

/// What is to be fetched before anything can be heard, in bytes.
pub fn needed(languages: &[String], folder: &std::path::Path) -> u64 { wf_voice::packs_for(languages, false, folder).iter().map(|p| p.bytes).sum() }
pub fn size(bytes: u64) -> String { format!("{} MB", wf_base::place::number((bytes as f64 / 1_000_000.0).ceil(), None, 0, 0)) }
/// Said where the disk is too full, instead of something about the connection.
pub fn no_room(w: &wf_words::Words, lacks: Option<u64>) -> Option<String> { lacks.map(|n| w.say("setup.space", &[("size", &size(n))])) }
/// At the start, and `quietly` when it was Windows that started us, or an update that nobody asked for.
pub fn begin(a: &mut App, quietly: bool) {
    a.fetched.is_quiet = quietly;
    if quietly { by_itself(a); } else { voices(a); }
}
/// Nobody has asked for it just now: where they pay by the megabyte it waits until they do, or until the connection is another.
fn by_itself(a: &mut App) {
    if a.fetched.is_asked_for { return get(a); }
    a.fetched.voices_at = None;
    let round = a.fetched.round;
    a.beside(a.fetched.costs.unwrap_or(wf_base::net::costs), move |a, costs| {
        if a.fetched.round != round { return; }
        if costs { a.fetched.voices_at = Some(a.now() + HOUR / 4); } else { get(a); }
    });
}
/// They want to speak and it is not here: it is fetched now, and this is what they are told.
pub fn is_missed(a: &mut App) -> Face {
    let has_failed = a.fetched.falls > 0 && a.fetched.voices.is_none();
    a.fetched.is_quiet = false;
    a.fetched.is_asked_for = true;
    if a.fetched.stop.is_none() { get(a); }
    if has_failed { line(Sign::Trouble, not_come(a)) } else { line(Sign::Time, a.say("voice.not_yet")) }
}
fn not_come(a: &App) -> String { no_room(&a.words, a.fetched.lacks).unwrap_or_else(|| a.say("voice.failed")) }
/// They want what the chosen languages need.
pub fn voices(a: &mut App) { a.fetched.is_asked_for = true; get(a); }
/// Fetches what the chosen languages need and is not here. What hears comes first.
fn get(a: &mut App) {
    if let Some(s) = a.fetched.stop.take() { s.set(); }
    a.fetched.round += 1;
    a.fetched.voices_at = None;
    // No test goes over the net.
    #[cfg(test)]
    if a.fetched.looks_at == u64::MAX { return; }
    let (round, folder, languages, speaks) = (a.fetched.round, a.home.join("models"), a.languages.clone(), a.settings.is("enableLocalTts", false));
    // With the microphone off nothing is heard, and nothing is fetched for it.
    let hears = a.settings.is("enableVoiceSession", true);
    let stop = Stop::new();
    a.fetched.stop = Some(stop.clone());
    let to = a.to.clone();
    let tell = move |p: Option<f32>| { let _ = to.send(Happens::Ready(Box::new(move |a| if a.fetched.round == round { came(a, p) }))); };
    a.beside(move || -> Result<bool, (String, Option<u64>)> {
        let mut missing: Vec<_> = wf_voice::packs_for(&languages, speaks, &folder).into_iter().filter(|p| !p.is_here && (hears || p.what == What::Speaks)).collect();
        missing.sort_by_key(|p| u8::from(p.what == What::Speaks));
        let all: u64 = missing.iter().map(|p| p.bytes).sum::<u64>().max(1);
        let (mut before, mut last, had_any) = (0u64, -1.0f32, !missing.is_empty());
        for p in &missing {
            wf_voice::get(p, &folder, &mut |part| { let now = (before as f32 + p.bytes as f32 * part) / all as f32; if now - last >= 0.01 { last = now; tell(Some(now.min(1.0))); } }, &stop).map_err(|e| (e, wf_voice::lacks(&folder, p.bytes)))?;
            before += p.bytes;
            // One more is there: the ear takes it into use between two sentences.
            tell(None);
        }
        wf_voice::tidy(&languages, speaks, &folder);
        Ok(had_any)
    }, move |a, r| {
        if a.fetched.round != round { return; }
        a.fetched.stop = None;
        a.fetched.voices = None;
        match r {
            Ok(_) => a.fetched.falls = 0,
            Err((e, lacks)) => {
                log::note("voice", format!("not fetched: {}", wf_base::text::one_line(&e, 200)));
                // Said the first time. After that it is tried again by itself, ever more seldom.
                a.fetched.lacks = lacks;
                if a.fetched.falls == 0 && !a.fetched.is_quiet { a.body.show(line(Sign::Trouble, not_come(a))); }
                a.fetched.falls += 1;
                a.fetched.voices_at = Some(a.now() + (30_000 << a.fetched.falls.min(7)));
            }
        }
        a.renew_window();
    });
}
fn came(a: &mut App, p: Option<f32>) {
    let was = a.fetched.voices;
    a.fetched.voices = p;
    match p {
        Some(p) => {
            // Told when it begins, and every fifth of the way.
            let step = |p: f32| (p * 5.0) as i32;
            if was.is_none_or(|w| step(w) != step(p)) && a.me.flow.is_idle() && !a.fetched.is_quiet && !is_telling(a) { a.body.show(line(Sign::Time, a.words.say("voice.getting", &[("percent", &percent(p)), ("keys", &a.keys())]))); }
        }
        None => {
            a.hearing();
            if was.is_none() || a.fetched.is_quiet { return a.renew_window(); }
            let t = if a.wakes() { a.words.say("voice.ready.wake", &[("phrase", &a.phrase())]) } else { a.words.say("voice.ready", &[("keys", &a.keys())]) };
            a.body.show(line(Sign::Done, t));
        }
    }
    a.renew_window();
}

// ---- the first minute

/// The first card: what to press and say, and the one thing that is missing. Once.
pub fn first_minute(a: &mut App) {
    if a.settings.is("introduced", false) { return; }
    if a.is_missing().is_none() { let _ = a.settings.set("introduced", true); }
    a.body.show(Face::Card(first_card(a)));
}
fn first_card(a: &App) -> Card {
    let is_missing = a.is_missing().is_some();
    let v = [("phrase", a.phrase()), ("keys", a.keys())];
    let v: Vec<(&str, &str)> = v.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let how = a.words.say(if a.wakes() { "first.say" } else { "first.press" }, &v);
    let mut buttons = Vec::new();
    let text = if is_missing {
        // Whoever has one on this computer already only signs in; else the best one is fetched. Nothing can be tried before that.
        let best = a.kins.iter().find(|k| k.program.is_some()).or_else(|| a.kins.iter().find(|k| k.can_get)).or_else(|| a.kins.iter().find(|k| k.id == wf_brain::CHATGPT));
        if let Some(k) = best { buttons.push(Button { is_first: true, ..button(format!("sign_in:{}", k.id), a.words.say("button.go_on_with", &[("name", &k.name)])) }); }
        buttons.push(button("window:ai", a.say("button.other")));
        a.say("first.connect")
    } else {
        for k in ["first.try.downloads", "first.try.space", "first.try.screen"] { let t = a.say(k); buttons.push(button(format!("do:{t}"), t)); }
        format!("{how}\n\n{}", a.words.say("first.private", &[("name", &a.mind().name)]))
    };
    buttons.extend(link_button(a));
    // Nothing else tells them how to go on: whoever was away for a moment still finds it there.
    Card { title: a.say("first.title"), text, buttons, seconds: if is_missing { f32::INFINITY } else { 300.0 }, ..Card::default() }
}

/// One button for all the other AI apps on this computer that cannot use Windfall yet. It names two of them, and says when there are more. Nobody but the person presses it.
fn link_button(a: &App) -> Option<Button> {
    // A trial leaves everybody else's settings alone.
    if !wf_base::files::trial().is_empty() { return None; }
    let them: Vec<&wf_door::App> = a.seen.apps.iter().filter(|p| p.is_here && !p.is_linked).collect();
    let text = match names(&them)[..] {
        [] => return None,
        [x] => a.words.say("first.apps.one", &[("x", x)]),
        [x, y] => a.words.say("first.apps.two", &[("x", x), ("y", y)]),
        [x, y, ..] => a.words.say("first.apps.more", &[("x", x), ("y", y)]),
    };
    Some(button(format!("link:{}", them.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(",")), text))
}
/// "GitHub Copilot & VS Code" share their settings and are one app here. The person knows two, and has to close the one that is open.
fn names<'a>(all: &[&'a wf_door::App]) -> Vec<&'a str> { all.iter().flat_map(|p| p.name.split(" & ")).collect() }
/// That button, or the one that takes it back: `ids` with commas between them. Each app's settings get one entry, or lose it again.
pub fn link(a: &mut App, ids: &str, on: bool) {
    let ids: Vec<String> = ids.split(',').map(String::from).collect();
    a.beside(move || (ids.into_iter().map(|id| { let r = wf_door::link(&id, on); (id, r) }).collect::<Vec<_>>(), wf_door::apps()), move |a, (r, apps)| { a.seen.apps = apps; linked(a, on, r); a.renew_window(); });
}
/// Whoever links an app has said yes to it: it is let in at the door from now on, and no more when they take that back. One that nobody knows for certain is asked about there.
pub fn let_in(a: &mut App, id: &str, on: bool) {
    let (its, was) = (wf_door::marks_of(id), a.settings.list("mayUse"));
    let mut may: Vec<String> = was.iter().filter(|m| on || !its.contains(m)).cloned().collect();
    if on { for m in its { if !may.contains(&m) { may.push(m); } } }
    if may != was && let Err(e) = a.settings.set("mayUse", wf_base::json::Json::List(may.into_iter().map(wf_base::json::Json::Str).collect())) { log::note("settings", e.to_string()); }
}
/// What came of it, in one line with the way back.
pub fn linked(a: &mut App, on: bool, r: Vec<(String, Result<(), String>)>) {
    for (id, _) in r.iter().filter(|(_, r)| r.is_ok()) { let_in(a, id, on); }
    let (well, failed): (Vec<_>, Vec<_>) = r.into_iter().partition(|(_, r)| r.is_ok());
    let of = |all: &[(String, Result<(), String>)]| a.seen.apps.iter().filter(|p| all.iter().any(|(id, _)| *id == p.id)).collect::<Vec<_>>();
    let (there, not) = (of(&well), of(&failed));
    for (_, e) in failed { if let Err(e) = e { log::note("apps", e); } }
    let bad = if not.is_empty() { String::new() } else { a.words.say("settings.apps.failed", &[("x", &names(&not).join(", "))]) };
    if there.is_empty() { a.body.show(line_with(Sign::Trouble, bad, button("window:apps", a.say("button.settings")), 0.0)); return; }
    let t = if !on { a.say("undo.done") } else { a.words.say(if there.iter().any(|p| p.runs) { "first.apps.restart" } else { "first.apps.done" }, &[("x", &names(&there).join(", "))]) };
    let t = if bad.is_empty() { t } else { format!("{}. {bad}", t.trim_end_matches('.')) };
    let sign = if !not.is_empty() { Sign::Trouble } else if on { Sign::Done } else { Sign::Undone };
    if !on { a.body.show(line(sign, t)); return; }
    let back = button(format!("unlink:{}", there.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(",")), a.say("button.undo"));
    // The card went with the press, and what it offers to try has not been tried yet.
    if a.me.flow.is_idle() { a.body.show(Face::Card(first_card(a))); }
    a.body.show(line_with(sign, t, back, 0.0));
}

// ---- a new version

pub fn due(a: &App) -> Option<u64> { [Some(a.fetched.looks_at), a.fetched.voices_at].into_iter().flatten().min() }
pub fn look(a: &mut App, now: u64) {
    if a.fetched.voices_at.is_some_and(|t| t <= now) { by_itself(a); }
    if a.fetched.looks_at > now { return; }
    // Every quarter of an hour whether one that lies ready can be put in place, and every sixth hour whether there is one.
    a.fetched.looks_at = now + HOUR / 4;
    let is_away = a.body.idle() > Duration::from_secs(600) && a.me.flow.is_idle() && !a.is_open() && a.desk.title().is_none() && !a.takes_back() && a.desk.at_work().is_empty() && a.window.is_none();
    if a.fetched.ready.is_some() { if is_away { put_in_place(a); } return; }
    if !a.settings.is("keepUpToDate", true) || wf_setup::here() != Here::Installed || a.fetched.gets_new || !a.fetched.was_costly && (now / (HOUR / 4)) % 24 != 0 { return; }
    a.fetched.gets_new = true;
    let channel = a.settings.text("updateChannel").unwrap_or_else(|| "stable".into());
    let costs = a.fetched.costs.unwrap_or(wf_base::net::costs);
    // Nobody has asked for it: where they pay by the megabyte it waits for another connection.
    a.beside(move || { if costs() { return (true, Ok(None)); } let stop = Stop::new(); (false, wf_setup::look_for_new(AT, &channel, &stop).and_then(|n| n.map(|n| wf_setup::fetch(&n, &stop).map(|p| (n, p))).transpose())) }, |a, (was_costly, r): (bool, Result<Option<(New, PathBuf)>, String>)| {
        // Between one network and the next there is none for a moment: the look that was to be made up for is still to come.
        (a.fetched.gets_new, a.fetched.was_costly) = (false, was_costly || a.fetched.was_costly && r.is_err());
        match r { Ok(Some((n, p))) => { a.fetched.new = Some(n.clone()); a.fetched.ready = Some((n, p)); a.renew_window(); } Ok(None) => {} Err(e) => log::note("update", e) }
    });
}
/// They want it now. What is being taken back is taken back to its end first, and then it goes by itself. A job is not cut off: they hear that one goes on.
pub fn update(a: &mut App) {
    if a.fetched.ready.is_none() { return; }
    if !a.desk.at_work().is_empty() { return a.body.show(line(Sign::None, a.say("update.busy"))); }
    if a.takes_back() { a.fetched.is_wanted = true; return; }
    put_in_place(a);
}
/// Nothing is taken back any more. True when the update waited for that: then nothing else is begun.
pub fn has_waited(a: &mut App) -> bool { if std::mem::take(&mut a.fetched.is_wanted) { update(a); } a.is_over }
/// Everything is closed first; `main` does it, since it holds what says that we are the only one.
fn put_in_place(a: &mut App) { a.then = a.fetched.ready.take(); a.is_over = a.then.is_some(); }
/// After a start with another version than the last one. 0.17 has never written down which one it was: its settings lie there, or its updater says so.
pub fn is_updated(a: &mut App, how: &Begun) { updated(a, how, wf_door::marks_of_linked, |a| {
    // What the apps that are linked with us have been told may have changed. A trial leaves everybody else's settings alone.
    if wf_base::files::trial().is_empty() { a.beside(|| for p in wf_door::apps().iter().filter(|p| p.is_linked) { if let Err(e) = wf_door::link(&p.id, true) { log::note("apps", e); } }, |_, ()| {}); }
}); }
/// It has just been told which version this is.
pub fn is_telling(a: &App) -> bool { a.now() < a.fetched.told_until }
pub fn updated(a: &mut App, how: &Begun, linked: fn() -> Vec<String>, renew: fn(&App)) {
    let v = wf_setup::version();
    let was = a.settings.text("lastVersion");
    if was.as_deref() == Some(v) { return; }
    let is_from_before = was.is_none() && (how.instead_of.is_some() || a.home.join("config.json").is_file());
    let _ = a.settings.set("lastVersion", v);
    if was.is_none() && !is_from_before { return; }
    if is_from_before {
        // They were let in there without a question. Now, before the first of them calls.
        let mut may = a.settings.list("mayUse");
        let new: Vec<String> = linked().into_iter().filter(|m| !may.contains(m)).collect();
        if !new.is_empty() { log::note("apps", format!("linked in 0.17 and let in: {}", new.join(", "))); may.extend(new); let _ = a.settings.set("mayUse", wf_base::json::Json::List(may.into_iter().map(wf_base::json::Json::Str).collect())); }
    }
    renew(a);
    // One that 0.17 has put in by itself while nobody was there is not talked about.
    if is_from_before && (how.quietly || how.instead_of.is_none()) { return; }
    a.fetched.told_until = a.now() + 8000;
    a.body.show(line_with(Sign::Done, a.words.say("update.now", &[("version", v)]), button("window:general", a.say("button.settings")), 8.0));
}
