//! The window with the settings and what is kept, and the menu of the icon. Built anew from what there is each time something changes; `wf-ui` knows
//! what has changed in it. A press comes back here with the name of its row.
use crate::app::{App, Happens, ME, UNDO_FOR};
use crate::desk;
use crate::faces::{button, line, line_with};
use crate::fetch;
use crate::flow::In;
use wf_base::json::Json;
use wf_base::text::one_line;
use wf_base::{log, stop::Stop, time};
use wf_brain::{Event, Kin, Why};
use wf_keep::{Entry, Went};
use wf_setup::Starts;
use wf_ui::{Button, Control, Face, Item, Pane, Pick, Row, Sign, TrayItem, Value};

/// What was looked up beside for the window, and what is going on in it.
#[derive(Default)]
pub struct Seen {
    pub apps: Vec<wf_door::App>, /** The last thing that was said about one of them. */ pub app_note: Option<(String, String)>,
    pub microphones: Vec<(String, String)>, pub starts: Option<Starts>,
    /// Being connected: which, how far, and what stops it.
    pub connects: Option<(String, Option<f32>, Stop)>,
    tries: Option<Try>, keys_note: String,
}
/// A wake phrase that is being tried out.
struct Try { phrase: String, heard: Vec<String>, misses: u32, note: String, was_open: bool }

pub fn tries_phrase(a: &App) -> bool { a.seen.tries.is_some() }
/// The phrase the ear is to listen for: the one on trial before the one that is set.
pub fn phrase(a: &App) -> String { a.seen.tries.as_ref().map_or_else(|| a.phrase(), |t| t.phrase.clone()) }

// ---- the menu of the icon

pub fn tray(a: &App, is_open: bool) -> Vec<TrayItem> {
    let item = |id: &str, text: String| TrayItem { id: id.into(), text, ..TrayItem::default() };
    let mut out = vec![item("listen", a.say(if is_open { "tray.quiet" } else { "tray.listen" })), item("write", a.say("tray.type"))];
    if let Some(n) = &a.fetched.new { out.insert(0, item("update", a.words.say("settings.update", &[("version", &n.version)]))); }
    out.push(TrayItem { ticked: Some(a.wakes()), ..item("wake", a.words.say("tray.wake", &[("phrase", &a.phrase())])) });
    out.extend(desk::tray(a));
    out.push(item("afresh", a.say("tray.afresh")));
    out.push(item("window:", a.say("tray.settings")));
    out.push(item("quit", a.say("tray.quit")));
    out
}

// ---- the window

/// What has to be looked for takes a moment: done beside, and the window is there meanwhile.
pub fn look_up(a: &App) {
    a.beside(|| (wf_door::apps(), wf_voice::microphones(), wf_setup::with_windows()), |a, (apps, mics, starts)| {
        (a.seen.apps, a.seen.microphones, a.seen.starts) = (apps, mics, Some(starts));
        a.renew_window();
    });
}
pub fn all(a: &App) -> Vec<Pane> {
    let pane = |id: &str, glyph: char, rows: Vec<Row>| Pane { id: id.into(), title: a.say(&format!("settings.pane.{id}")), glyph: Some(glyph), rows };
    vec![
        pane("talk", '\u{E720}', talk(a)), pane("ai", '\u{E99A}', ai(a)), pane("safety", '\u{EA18}', safety(a)), pane("general", '\u{E713}', general(a)),
        pane("routines", '\u{E8EE}', routines(a)), pane("memory", '\u{E8F1}', memory(a)), pane("later", '\u{E823}', later(a)), pane("history", '\u{E81C}', history(a)), pane("apps", '\u{E71D}', apps(a)),
    ]
}
/// A row called `id` with the texts `settings.<key>` and `settings.<key>.note`, when there is one.
fn row(a: &App, id: &str, key: &str, control: Control) -> Row {
    let note = format!("settings.{key}.note");
    Row { id: id.into(), title: a.say(&format!("settings.{key}")), note: if a.words.has(&note) { a.say(&note) } else { String::new() }, control, ..Row::default() }
}
fn only_note(id: &str, text: String) -> Row { Row { id: id.into(), note: text, ..Row::default() } }
fn small(a: &App, id: &str, key: &str) -> Button { button(id, a.say(key)) }

fn talk(a: &App) -> Vec<Row> {
    let mut out = Vec::new();
    // What it is for stands beside the words, which would have nothing beside them.
    let mut wake = row(a, "wake", "wake", Control::Switch(a.wakes()));
    wake.note.clear();
    out.push(wake);
    let (value, note) = match &a.seen.tries { Some(t) => (t.phrase.clone(), t.note.clone()), None => (a.phrase(), a.say("settings.wake.note")) };
    out.push(Row { id: "phrase".into(), note, control: Control::Text { value, hint: "Hey Windfall".into() }, words: a.say("settings.wake"), ..Row::default() });
    let mut keys = row(a, "keys", "keys", Control::Keys(a.keys()));
    if !a.seen.keys_note.is_empty() { keys.note.clone_from(&a.seen.keys_note); }
    out.push(keys);
    // Whoever only types has none ticked, so that one press on a language is enough to be heard again.
    let mut languages = row(a, "languages", "languages", Control::Many { options: language_picks(if a.may_hear() { &a.languages } else { &[] }), find: a.say("setup.find") });
    if let Some(p) = a.fetched.voices { languages.note = a.words.say("settings.languages.getting", &[("percent", &percent(p))]); }
    out.push(languages);
    let chosen = a.settings.text("microphone").unwrap_or_default();
    let options = std::iter::once((String::new(), a.say("settings.microphone.auto"))).chain(a.seen.microphones.iter().cloned()).collect();
    out.push(row(a, "microphone", "microphone", Control::Choice { options, chosen }));
    let quiet = a.settings.number("endSessionAfterSeconds", 30, 0, 3600);
    let options = [15, 30, 60, 120].iter().map(|n| (n.to_string(), format!("{n} s"))).chain([("0".to_string(), a.say("settings.quiet.never"))]).collect();
    out.push(row(a, "quiet", "quiet", Control::Choice { options, chosen: quiet.to_string() }));
    out.push(row(a, "aloud", "aloud", Control::Switch(a.settings.is("enableLocalTts", false))));
    out
}
/// Every language that can be heard, by its own name; those that are ticked first.
pub fn language_picks(on: &[String]) -> Vec<Pick> {
    let mut l: Vec<Pick> = wf_words::languages().iter().filter(|l| wf_voice::can_hear(l.0)).map(|l| Pick { id: l.0.into(), title: l.1.into(), note: if l.1 == l.2 { String::new() } else { l.2.into() }, on: on.iter().any(|o| o == l.0) }).collect();
    l.sort_by_key(|p| !p.on);
    l
}
pub fn percent(p: f32) -> String { format!("{:.0} %", (p * 100.0).clamp(0.0, 100.0)) }

fn ai(a: &App) -> Vec<Row> {
    let mind = a.mind();
    let mut items = Vec::new();
    for k in &a.kins {
        let is_chosen = k.id == mind.id;
        let is_here = k.program.is_some() || k.id == wf_brain::CHATGPT && k.signed_in == Some(true);
        let gets = a.seen.connects.as_ref().filter(|c| c.0 == k.id);
        if !is_here && !k.can_get && k.id != wf_brain::CHATGPT && gets.is_none() { continue; }
        let note = match gets {
            Some((_, Some(p), _)) => a.words.say("brain.getting", &[("name", &k.name), ("percent", &percent(*p))]),
            Some(_) => a.words.say("brain.sign_in", &[("name", &k.name)]),
            None if is_here && k.signed_in == Some(false) => a.say("settings.ai.signed_out"),
            None => a.say(if is_here { "settings.ai.here" } else { "settings.ai.get" }),
        };
        let mut buttons = Vec::new();
        if gets.is_some() { buttons.push(small(a, "cancel", "button.cancel")); }
        // The words OpenAI asks for, letter by letter.
        else if k.id == wf_brain::CHATGPT && k.signed_in != Some(true) { buttons.push(button("connect", a.words.say("button.go_on_with", &[("name", "ChatGPT")]))); }
        else if is_here && k.signed_in == Some(false) { buttons.push(small(a, "connect", "button.sign_in")); }
        else if !is_chosen { buttons.push(small(a, "connect", "button.connect")); }
        else if k.id == wf_brain::CHATGPT { buttons.push(button("usage", "Manage usage".into())); buttons.push(small(a, "sign_out", "button.sign_out")); }
        let note = if is_chosen && k.id == wf_brain::CHATGPT { "Using ChatGPT plan".into() } else { note };
        items.push(Item { id: k.id.clone(), title: k.name.clone(), note, sign: if is_chosen { Sign::Done } else { Sign::None }, buttons, ..Item::default() });
    }
    let mut out = vec![row(a, "assistant", "ai", Control::Items(items))];
    if let Some(l) = a.limits.iter().max_by(|x, y| x.used.total_cmp(&y.used)) { out.push(Row { id: "used".into(), title: a.words.say("settings.ai.used", &[("percent", &percent(l.used as f32))]), control: Control::Progress(l.used as f32), ..Row::default() }); }
    let options = [("auto", "settings.auto"), ("lite", "settings.thought.little"), ("pro", "settings.thought.much")].iter().map(|(i, k)| (i.to_string(), a.say(k))).collect();
    out.push(row(a, "thought", "thought", Control::Choice { options, chosen: a.settings.text("defaultBrainGear").filter(|g| g == "lite" || g == "pro").unwrap_or_else(|| "auto".into()) }));
    let under = a.say("settings.ai.own");
    let chosen = a.settings.text("assistantModel").unwrap_or_default();
    let model = match a.models.as_ref().filter(|m| m.0 == mind.id) {
        Some((_, l)) => {
            let mut options: Vec<(String, String)> = std::iter::once((String::new(), a.say("settings.auto"))).chain(l.iter().cloned()).collect();
            if !options.iter().any(|o| o.0 == chosen) { options.push((chosen.clone(), chosen.clone())); }
            Control::Choice { options, chosen }
        }
        // It does not say which it has, or nothing has been asked of it yet.
        None => Control::Text { value: chosen, hint: a.say("settings.auto") },
    };
    out.push(Row { under: under.clone(), ..row(a, "model", "model", model) });
    out.push(Row { id: "command".into(), title: a.say("settings.ai.own.hint"), control: Control::Text { value: a.settings.text("assistantCommand").unwrap_or_default(), hint: String::new() }, under, ..Row::default() });
    out
}
fn safety(a: &App) -> Vec<Row> {
    let chosen = a.me.flow.ways.mode.clone();
    let of = |m: &str| match m { "fullLive" => "settings.ask.serious", "dryRun" => "settings.ask.tell", _ => "settings.ask.risky" };
    let options = ["tieredLive", "fullLive", "dryRun"].iter().map(|m| (m.to_string(), a.say(of(m)))).collect();
    let note = a.say(&format!("{}.note", of(&chosen)));
    vec![Row { note, ..row(a, "ask", "ask", Control::Choice { options, chosen }) }]
}
fn general(a: &App) -> Vec<Row> {
    let mut out = Vec::new();
    if let Some(n) = &a.fetched.new { out.push(Row { id: "update".into(), title: a.words.say("settings.update", &[("version", &n.version)]), note: a.say("settings.update.note"), is_new: true, control: Control::Buttons(vec![Button { is_first: true, ..small(a, "now", "button.update") }]), ..Row::default() }); }
    let options = std::iter::once(("auto".to_string(), a.say("settings.shown.auto"))).chain(wf_words::languages().iter().map(|l| (l.0.to_string(), l.1.to_string()))).collect();
    out.push(row(a, "shown", "shown", Control::Choice { options, chosen: a.settings.text("language").unwrap_or_else(|| "auto".into()) }));
    let mut start = row(a, "start", "start", Control::Switch(a.seen.starts == Some(Starts::On)));
    if a.seen.starts == Some(Starts::OffInWindows) { start.note = a.say("settings.start.blocked"); start.control = Control::Buttons(vec![small(a, "windows", "button.settings")]); }
    out.push(start);
    out.push(row(a, "leaf", "leaf", Control::Switch(a.settings.is("keepLeafOnScreen", false))));
    if !a.settings.get("capsuleAt").is_null() { out.push(Row { id: "leaf_back".into(), control: Control::Buttons(vec![button("back", a.say("settings.leaf.back"))]), ..Row::default() }); }
    out.push(row(a, "captures", "captures", Control::Switch(a.settings.is("showInRecordings", false))));
    out.push(row(a, "fresh", "fresh", Control::Switch(a.settings.is("keepUpToDate", true))));
    out.push(Row { id: "about".into(), note: a.words.say("settings.version", &[("version", wf_setup::version())]), control: Control::Buttons(vec![button("report", a.say("settings.report"))]), ..Row::default() });
    out
}
fn routines(a: &App) -> Vec<Row> {
    let mut all = a.kept.reflexes.all();
    all.sort_by(|x, y| y.is_saved.cmp(&x.is_saved).then(y.used.total_cmp(&x.used)));
    let items: Vec<Item> = all.iter().filter(|r| r.is_saved || !r.on_trial).map(|r| Item {
        id: r.id.clone(), title: a.words.say("settings.routines.says", &[("x", r.words.first().map_or("", |w| w))]), note: if r.is_saved { String::new() } else { a.say("settings.routines.learned") },
        buttons: vec![small(a, "remove", "button.remove")], more: r.script.clone(), ..Item::default()
    }).collect();
    vec![only_note("routines_note", a.say("settings.routines.note")), listed(a, "routines", items, "settings.routines.empty")]
}
fn listed(a: &App, id: &str, items: Vec<Item>, empty: &str) -> Row { if items.is_empty() { only_note(id, a.say(empty)) } else { Row { id: id.into(), control: Control::Items(items), ..Row::default() } } }
fn memory(a: &App) -> Vec<Row> {
    let items = a.kept.memory.all().iter().rev().map(|f| Item { id: f.text.clone(), title: f.text.clone(), note: f.about.clone(), buttons: vec![small(a, "remove", "button.remove")], ..Item::default() }).collect();
    vec![only_note("memory_note", a.say("settings.memory.note")), listed(a, "memory", items, "settings.memory.empty")]
}
fn later(a: &App) -> Vec<Row> {
    let mut all = a.kept.later.all();
    all.sort_by(|x, y| x.next.total_cmp(&y.next));
    let items = all.iter().map(|l| Item { id: l.id.clone(), title: l.text.clone(), when: a.when(l), sign: Sign::Time, buttons: vec![small(a, "remove", "button.remove")], ..Item::default() }).collect();
    vec![listed(a, "later", items, "later.empty")]
}
fn history(a: &App) -> Vec<Row> {
    let now = time::now();
    let undo = a.home.join("undo");
    // Of what was there before they cleared the list only the way back is left.
    let items: Vec<Item> = a.kept.activity.last(100).iter().filter(|e| !(e.said.is_empty() && e.answer.is_empty())).map(|e| {
        // Only the last few are kept, however new the others are.
        let can_undo = e.went != Went::Undone && e.at > now - UNDO_FOR && e.kept.as_ref().is_some_and(|k| k.split(',').any(|k| undo.join(k).is_dir()));
        Item {
            id: e.request.clone(), title: one_line(&e.said, 120), note: one_line(&e.answer, 200), when: a.clock(e.at),
            sign: match e.went { Went::Well => Sign::Done, Went::Unsure => Sign::Unsure, Went::Badly => Sign::Trouble, Went::Stopped => Sign::Paused, Went::Undone => Sign::Undone },
            buttons: if can_undo { vec![small(a, "undo", "button.undo")] } else { Vec::new() }, more: e.acts.join("\n"),
        }
    }).collect();
    let has_any = !items.is_empty();
    let mut out = vec![only_note("history_note", a.say("settings.history.note")), listed(a, "history", items, "settings.memory.empty")];
    if has_any { out.push(Row { id: "history_clear".into(), note: a.say("settings.history.clear.note"), control: Control::Buttons(vec![small(a, "clear", "button.clear")]), ..Row::default() }); }
    out
}
fn apps(a: &App) -> Vec<Row> {
    let mut out = vec![only_note("apps_note", a.say("settings.apps.note"))];
    for p in a.seen.apps.iter().filter(|p| p.is_here) {
        let note = match &a.seen.app_note { Some((id, t)) if *id == p.id => t.clone(), _ => String::new() };
        out.push(Row { id: format!("app:{}", p.id), title: p.name.clone(), note, control: Control::Switch(p.is_linked), ..Row::default() });
    }
    // Those that asked while nobody was there.
    for (n, c) in &a.knocked {
        let (title, note) = (if c.name.is_empty() { a.say("settings.apps.other") } else { c.name.clone() }, a.say("door.use.note"));
        out.push(Row { id: format!("knocked:{n}"), title, note: if c.signer.is_none() { format!("{}\n{} {note}", c.program, a.say("door.unknown")) } else { note }, control: Control::Buttons(vec![button("allow", a.say("button.allow"))]), ..Row::default() });
    }
    // Those that were let in when they asked, with a way to take it back. One that has a switch above has it there.
    let has_switch = |m: &str| a.seen.apps.iter().any(|p| p.is_here && p.is_linked && wf_door::marks_of(&p.id).iter().any(|k| k == m));
    for m in a.settings.list("mayUse").into_iter().filter(|m| !has_switch(m)) { out.push(Row { id: format!("may:{m}"), title: name_of_mark(&m), note: a.say("settings.apps.may"), control: Control::Buttons(vec![button("take_away", a.say("button.remove"))]), ..Row::default() }); }
    out.push(Row { id: "other".into(), title: a.say("settings.apps.other"), control: Control::Buttons(vec![button("copy", a.say("settings.apps.copy"))]), ..Row::default() });
    out
}

/// What the person knows an app by: the product it is signed as, its name in the Store, or the name of its file.
fn name_of_mark(m: &str) -> String {
    match m.split_once('|') {
        Some(("package", family)) => family.split('_').next().unwrap_or(family).to_string(),
        Some((file, _)) if file.contains('\\') => std::path::Path::new(file).file_stem().map_or_else(|| file.to_string(), |n| n.to_string_lossy().into_owned()),
        Some((_, product)) => product.to_string(),
        None => m.to_string(),
    }
}

// ---- what is changed

/// Written down, and everything that hangs on it with it.
fn keep(a: &mut App, key: &str, v: impl Into<Json>) {
    if let Err(e) = a.settings.set(key, v) { log::note("settings", format!("{key}: {e}")); a.body.show(line(Sign::Trouble, a.say("settings.unsaved"))); }
    a.read_settings();
}
pub fn set(a: &mut App, row: &str, v: Value) {
    match (row, v) {
        ("wake", Value::On(on)) => { a.ear.is_off = false; if on && !a.settings.is("enableVoiceSession", true) { let _ = a.settings.set("enableVoiceSession", true); fetch::voices(a); } keep(a, "enableWakeWord", on); }
        ("phrase", Value::Text(t)) => try_phrase(a, &t),
        // The field waits for keys: the talk key itself may be one of them.
        ("keys", Value::Keys(k)) if k.is_empty() => { a.seen.keys_note = a.say("settings.keys.choose"); a.body.shortcuts(wf_hands::Shortcuts::default()); }
        ("keys", Value::Keys(k)) => {
            let is_good = wf_hands::Guard::can_be(&k);
            a.seen.keys_note = if is_good { String::new() } else { a.say("settings.keys.bad") };
            if is_good { keep(a, "hotkey", k); } else { a.read_settings(); }
        }
        ("languages", Value::Ticked(l)) if !l.is_empty() => { if !a.may_hear() { let _ = a.settings.set("enableVoiceSession", true); } keep(a, "speechLanguages", Json::List(l.into_iter().map(Json::Str).collect())); fetch::voices(a); }
        // Without a language nothing is heard, as when none was chosen at the beginning. Which they were is kept for when it is switched on again.
        ("languages", Value::Ticked(_)) => { keep(a, "enableVoiceSession", false); fetch::voices(a); }
        ("microphone", Value::Chosen(m)) => keep(a, "microphone", if m.is_empty() { Json::Null } else { Json::Str(m) }),
        ("quiet", Value::Chosen(s)) => keep(a, "endSessionAfterSeconds", Json::Int(s.parse().unwrap_or(30))),
        ("aloud", Value::On(on)) => { keep(a, "enableLocalTts", on); if on { let l = a.words.language(); a.body.say(&a.say("settings.aloud.sample"), Some(l), true); fetch::voices(a); } }
        ("thought", Value::Chosen(t)) => keep(a, "defaultBrainGear", t),
        ("model", Value::Text(t) | Value::Chosen(t)) => keep(a, "assistantModel", some(&t)),
        ("command", Value::Text(t)) => { keep(a, "assistantCommand", some(&t)); a.look_for_kins(); }
        ("ask", Value::Chosen(m)) => keep(a, "defaultSafetyMode", m),
        ("shown", Value::Chosen(l)) => keep(a, "language", l),
        ("start", Value::On(on)) => a.beside(move || wf_setup::set_with_windows(on), |a, r| {
            match r { Ok(s) => a.seen.starts = Some(s), Err(e) => { log::note("settings", e); a.body.show(line(Sign::Trouble, a.say("settings.refused"))); } }
            a.renew_window();
        }),
        ("leaf", Value::On(on)) => keep(a, "keepLeafOnScreen", on),
        ("captures", Value::On(on)) => keep(a, "showInRecordings", on),
        ("fresh", Value::On(on)) => keep(a, "keepUpToDate", on),
        (app, Value::On(on)) if app.starts_with("app:") => link(a, app[4..].to_string(), on),
        _ => {}
    }
    a.renew_window();
}
fn some(t: &str) -> Json { if t.trim().is_empty() { Json::Null } else { Json::Str(t.trim().into()) } }
fn link(a: &mut App, id: String, on: bool) {
    let its = id.clone();
    a.beside(move || (wf_door::link(&its, on), wf_door::apps()), move |a, (r, apps)| { a.seen.apps = apps; linked(a, &id, on, r); });
}
/// What came of it stands under its row.
pub fn linked(a: &mut App, id: &str, on: bool, r: Result<(), String>) {
    if r.is_ok() { fetch::let_in(a, id, on); }
    let Some(p) = a.seen.apps.iter().find(|p| p.id == id) else { return };
    let key = match r { Ok(()) if p.runs => "settings.apps.restart", Ok(()) => "", Err(e) => { log::note("apps", e); "settings.apps.failed" } };
    a.seen.app_note = (!key.is_empty()).then(|| (id.to_string(), a.words.say(key, &[("x", &p.name)])));
    a.renew_window();
}
pub fn pressed(a: &mut App, row: &str, item: Option<&str>, b: &str) {
    match (row, item, b) {
        ("assistant", Some(id), "connect") => sign_in(a, id, false),
        ("assistant", _, "cancel") => { if let Some((_, _, s)) = a.seen.connects.take() { s.set(); a.body.show(line(Sign::None, String::new())); } }
        ("assistant", _, "usage") => a.body.open("https://chatgpt.com/settings/usage"),
        ("assistant", Some(id), "sign_out") => { if let Some(k) = a.kins.iter().find(|k| k.id == id).cloned() { a.beside(move || { let r = wf_brain::sign_out(&k, &Stop::new()); (k.id, r) }, |a, (id, r)| { if let Err(e) = r { log::note("brain", e); } has_signed_out(a, &id); a.look_for_kins(); }); } }
        ("update", _, _) => fetch::update(a),
        (may, _, "take_away") if may.starts_with("may:") => { let left: Vec<Json> = a.settings.list("mayUse").into_iter().filter(|m| *m != may[4..]).map(Json::Str).collect(); keep(a, "mayUse", Json::List(left)); a.renew_window(); }
        (k, _, "allow") if k.starts_with("knocked:") => { let its = k[8..].parse::<u64>().ok().and_then(|n| a.knocked.iter().find(|k| k.0 == n)).map(|k| k.1.clone()); if let Some(c) = its { a.may_use(&c); } }
        ("start", _, _) => a.body.open("ms-settings:startupapps"),
        ("leaf_back", _, _) => keep(a, "capsuleAt", Json::Null),
        ("about", _, _) => a.body.open(&format!("https://github.com/linkoinsight/windfall/issues/new?title=Windfall%20{}", wf_setup::version())),
        ("routines", Some(id), _) => match a.kept.reflexes.remove(id) {
            Ok(Some(r)) => { a.body.show(line_with(Sign::Done, a.words.say("later.removed", &[("x", r.words.first().map_or("", |w| w))]), button("reflex_back", a.say("button.undo")), 0.0)); a.lately.removed = Some(r); }
            Ok(None) => {}
            Err(e) => log::note("keep", e),
        },
        ("memory", Some(t), _) => {
            let Some(f) = a.kept.memory.all().into_iter().find(|f| f.text == t) else { return };
            match a.kept.memory.take_away(&f) {
                Ok(is) => { let gone = if is { vec![f.clone()] } else { Vec::new() }; a.body.show(line_with(Sign::Done, a.words.say("memory.gone", &[("x", &one_line(&f.text, 90))]), button("facts_back", a.say("button.undo")), 0.0)); a.lately.facts = gone; a.lately.kept = None; a.renew_start(); }
                Err(e) => log::note("keep", e),
            }
        }
        ("later", Some(id), _) => a.take_away(id),
        ("history", Some(request), "undo") => a.undo_one(Some(request)),
        ("history_clear", _, _) => {
            // What was done can still be taken back, and nothing says any more what it was.
            let kept: Vec<Entry> = a.kept.activity.last(usize::MAX).into_iter().rev().filter(|e| e.kept.is_some() && e.went != Went::Undone && e.at > time::now() - UNDO_FOR).map(|e| Entry { at: e.at, went: e.went, kept: e.kept, request: e.request, ..Entry::default() }).collect();
            match a.kept.activity.clear() { Err(e) => log::note("keep", e), Ok(()) => { for e in kept { if let Err(e) = a.kept.activity.add(e) { log::note("keep", e); } } let _ = a.settings.set("clearedBefore", Json::Int(time::now().ceil() as i64)); a.say_no_more_of_it(); } }
        }
        ("other", _, _) => { let t = wf_door::by_hand(); a.beside(move || crate::shell::to_clipboard(&t), |a, ok| if ok { a.body.show(line(Sign::Done, a.say("button.copied"))); }); }
        _ => {}
    }
    a.renew_window();
}

// ---- the wake phrase

fn try_phrase(a: &mut App, t: &str) {
    let t = one_line(t.trim().trim_end_matches(['.', '!', ',']), 60);
    if t.is_empty() || t.to_lowercase() == a.phrase().to_lowercase() { a.seen.tries = None; return a.hearing(); }
    let words: Vec<&str> = t.split_whitespace().collect();
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    let wrong = if words.len() > 3 { "settings.wake.long" } else if words.len() == 1 && letters < 5 { "settings.wake.bare" } else if words.iter().map(|w| w.chars().count()).max().unwrap_or(0) < 4 { "settings.wake.short" } else if wf_words::meant(&t, &a.languages).is_some() { "settings.wake.taken" } else { "" };
    let was_open = a.is_open();
    let note = if wrong.is_empty() { a.words.say("settings.wake.say", &[("phrase", &t)]) } else { a.say(wrong) };
    if wrong.is_empty() { a.close_talk(); a.seen.tries = Some(Try { phrase: t, heard: Vec::new(), misses: 0, note, was_open }); a.hearing(); }
    else { a.seen.tries = None; a.body.show(line(Sign::Trouble, note)); }
}
/// While one is tried: whether it was heard as it should be. Twice, so that a chance does not count.
pub fn heard_phrase(a: &mut App, text: &str) {
    let Some(t) = &mut a.seen.tries else { return };
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (h, p) = (plain(text), plain(&t.phrase));
    if h.is_empty() { return; }
    if wf_base::text::distance(&h, &p) * 2 > p.chars().count().max(4) {
        t.misses += 1;
        if t.misses >= 4 {
            let phrase = a.phrase();
            a.seen.tries = None;
            a.body.show(line(Sign::Trouble, a.words.say("settings.wake.kept", &[("phrase", &phrase)])));
            a.hearing();
        } else { t.note = a.words.say("settings.wake.heard", &[("x", &one_line(text, 40))]); }
        return a.renew_window();
    }
    t.heard.push(text.trim().to_lowercase());
    if t.heard.len() < 2 { t.note = a.words.say("settings.wake.once_more", &[]); return a.renew_window(); }
    let Some(mut t) = a.seen.tries.take() else { return };
    t.heard.dedup();
    let _ = a.settings.set("wakeHeardAs", Json::List(t.heard.into_iter().map(Json::Str).collect()));
    let _ = a.settings.set("enableWakeWord", true);
    a.ear.is_off = false;
    keep(a, "wakePhrase", t.phrase.as_str());
    a.body.show(line(Sign::Done, a.words.say("settings.wake.now", &[("phrase", &t.phrase)])));
    if t.was_open { a.open_talk(); }
    a.renew_window();
}
/// The window is gone: what was going on only in it ends.
pub fn closed(a: &mut App) {
    a.seen.keys_note.clear();
    a.seen.app_note = None;
    if a.seen.tries.take().is_some() { a.hearing(); }
}

// ---- the assistant

/// This one from now on.
pub fn choose(a: &mut App, id: &str) {
    // Another maker's model is nothing to it.
    if a.mind().id != id { let _ = a.settings.set("assistantModel", Json::Null); }
    keep(a, "assistant", id);
    a.renew_window();
}
/// Nobody is asked through this one any more, and it is not here until it is looked for again.
pub fn has_signed_out(a: &mut App, id: &str) { a.kins.retain(|k| k.id != id); keep(a, "assistant", Json::Null); }
/// On this computer, or nothing that has to be.
fn is_there(k: &Kin) -> bool { k.program.is_some() || k.id == wf_brain::CHATGPT }
/// Fetched when it is not here, signed in to when it has to be, and then it is the one that is asked. What was asked meanwhile is done. `anew`: it has said
/// itself that nobody is signed in, and then it does not matter what its file says.
pub fn sign_in(a: &mut App, id: &str, anew: bool) {
    if a.seen.connects.is_some() { return; }
    let Some(k) = a.kins.iter().find(|k| k.id == id).cloned() else { return };
    let is_here = is_there(&k);
    if is_here && k.signed_in == Some(true) && !anew { return choose(a, id); }
    let (stop, to) = (Stop::new(), a.to.clone());
    a.seen.connects = Some((id.into(), (!is_here).then_some(0.0), stop.clone()));
    let own = a.settings.text("assistantCommand");
    let its = k.clone();
    let said = a.words.say(if is_here { "brain.sign_in" } else { "brain.preparing" }, &[("name", &k.name)]);
    a.body.show(if is_here { line(Sign::Time, said) } else { until_more(said) });
    a.beside(move || {
        let id = its.id.clone();
        let tell = |f: Box<dyn FnOnce(&mut App, &str) + Send>| { let id = id.clone(); let _ = to.send(Happens::Ready(Box::new(move |a| f(a, &id)))); };
        connect(its, anew, &Does {
            known: &|| wf_brain::known(own.as_deref()),
            get: &|id| { let mut last = 0.0; wf_brain::get(id, &mut |p| if p - last >= 0.01 { last = p; tell(Box::new(move |a, id| got(a, id, Some(p)))); }, &stop) },
            comes: &|all| tell(Box::new(move |a, _| a.kins = all)),
            sign_in: &|k| { tell(Box::new(|a, id| got(a, id, None))); wf_brain::sign_in(k, &stop) },
        })
    }, move |a, r| connected(a, &k, anew, r));
    a.renew_window();
}
/// What `connect` asks of the computer, so that it can be tried without one. `comes` hears what is here when that has changed on the way.
struct Does<'a> { known: &'a dyn Fn() -> Vec<Kin>, get: &'a dyn Fn(&str) -> Result<(), (Why, String)>, comes: &'a dyn Fn(Vec<Kin>), sign_in: &'a dyn Fn(&Kin) -> Result<(), String> }
/// All that are here when it has gone well, or the text that says where it failed, and what was said there.
type Connected = Result<Vec<Kin>, (&'static str, String)>;
fn connect(mut k: Kin, anew: bool, does: &Does) -> Connected {
    if !is_there(&k) {
        let look = || { let all = (does.known)(); let it = all.iter().find(|n| n.id == k.id && is_there(n)).cloned(); it.map(|it| (it, all)) };
        // They may have fetched it themselves since it was last looked for: that is what "by hand" asks them to do.
        let it = match look() {
            Some(it) => Some(it),
            None => { (does.get)(&k.id).map_err(|(why, e)| (if why == Why::Offline { "brain.offline" } else { "brain.by_hand" }, e))?; look() }
        };
        let (it, all) = it.ok_or_else(|| ("brain.by_hand", "it is not here after it was fetched".to_string()))?;
        // It is here from now on, also when nothing comes of the sign-in.
        (does.comes)(all);
        k = it;
    }
    if anew || k.signed_in != Some(true) { (does.sign_in)(&k).map_err(|e| ("brain.not_connected", e))?; }
    Ok((does.known)())
}
pub fn connected(a: &mut App, k: &Kin, anew: bool, r: Connected) {
    // Given up, and perhaps another one has begun since.
    if a.seen.connects.as_ref().is_none_or(|c| c.0 != k.id) { return; }
    a.seen.connects = None;
    let name = [("name", k.name.as_str()), ("maker", k.maker.as_str())];
    match r {
        Ok(kins) => {
            a.kins = kins;
            // One that has run since before goes by the old sign-in, and a new one is started.
            let is_old = a.me.is_awake() && a.me.start.as_ref().is_some_and(|s| s.kin.id == k.id);
            choose(a, &k.id);
            if is_old { a.take(ME, In::Brain(Event::Gone)); }
            a.me.wake();
            a.body.show(line(Sign::Done, a.words.say("brain.connected", &name)));
            // OpenAI asks that this is said once.
            if k.id == wf_brain::CHATGPT && !a.settings.is("knowsChatgptPlan", false) { let _ = a.settings.set("knowsChatgptPlan", true); a.body.show(line_with(Sign::None, "You're using your ChatGPT plan".into(), button("got_it", "Got it".into()), 60.0)); }
            if a.me.flow.can_go_on() { a.take(ME, In::GoOn); }
            fetch::first_minute(a);
        }
        Err((text, e)) => {
            log::note("brain", format!("{}: {}", k.id, one_line(&e, 200)));
            let t = a.words.say(text, &name);
            // Where the same once more may help.
            let again = (text != "brain.by_hand").then(|| button(format!("{}:{}", if anew { "sign_in_anew" } else { "sign_in" }, k.id), a.say("button.again")));
            a.body.show(match again { Some(b) => line_with(Sign::Trouble, t, b, 30.0), None => line(Sign::Trouble, t) });
            // It may have been fetched, and only the sign-in is left.
            if a.me.start.is_none() { a.renew_start(); }
        }
    }
    a.renew_window();
}
/// A line that stands until the next one.
fn until_more(text: String) -> Face { Face::Line { sign: Sign::Time, text, button: None, seconds: f32::INFINITY } }
fn got(a: &mut App, id: &str, p: Option<f32>) {
    let Some(c) = a.seen.connects.as_mut().filter(|c| c.0 == id) else { return };
    let was_fetched = c.1.is_some() && p.is_none();
    c.1 = p;
    let name = a.kins.iter().find(|k| k.id == id).map_or(id.to_string(), |k| k.name.clone());
    if was_fetched { a.body.show(line(Sign::Time, a.words.say("brain.sign_in", &[("name", &name)]))); }
    // It may take a minute, and nothing else on the screen tells them that something is going on.
    else if let Some(p) = p && a.me.flow.is_idle() && !fetch::is_telling(a) { a.body.show(until_more(a.words.say("brain.getting", &[("name", &name), ("percent", &percent(p))]))); }
    a.renew_window();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// What came of it, and what was done on the way. `seen` is what is here each time it is looked for.
    fn goes(k: &Kin, anew: bool, seen: &[&Kin], got: Result<(), Why>, signs: bool) -> (Result<(), &'static str>, Vec<String>) {
        let (did, n) = (RefCell::new(Vec::new()), Cell::new(0));
        let note = |t: String| did.borrow_mut().push(t);
        let r = connect(k.clone(), anew, &Does {
            known: &|| { let i = n.replace(n.get() + 1); vec![seen[i.min(seen.len() - 1)].clone()] },
            get: &|id| { note(format!("get {id}")); got.map_err(|w| (w, "no".into())) },
            comes: &|all| note(format!("here {}", all.iter().any(is_there))),
            sign_in: &|k| { note(format!("sign in {}", k.program.is_some())); if signs { Ok(()) } else { Err("closed".into()) } },
        });
        (r.map(|_| ()).map_err(|e| e.0), did.into_inner())
    }
    #[test]
    fn where_it_failed_is_kept_apart() {
        let away = Kin { id: "claude".into(), can_get: true, ..Kin::default() };
        let out = Kin { program: Some("claude.exe".into()), signed_in: Some(false), ..away.clone() };
        let is = |r: (Result<(), &'static str>, Vec<String>), well: Result<(), &'static str>, did: &[&str]| assert_eq!((r.0, r.1.iter().map(String::as_str).collect::<Vec<_>>()), (well, did.to_vec()));
        is(goes(&away, false, &[&away], Err(Why::Offline), true), Err("brain.offline"), &["get claude"]);
        is(goes(&away, false, &[&away], Err(Why::NotThere), true), Err("brain.by_hand"), &["get claude"]);
        is(goes(&away, false, &[&away], Ok(()), true), Err("brain.by_hand"), &["get claude"]);
        // Fetched, and only then closed: it is here, and not to be fetched by hand.
        is(goes(&away, false, &[&away, &out], Ok(()), false), Err("brain.not_connected"), &["get claude", "here true", "sign in true"]);
        is(goes(&away, false, &[&away, &out], Ok(()), true), Ok(()), &["get claude", "here true", "sign in true"]);
        // By hand, meanwhile.
        is(goes(&away, false, &[&out], Err(Why::NotThere), true), Ok(()), &["here true", "sign in true"]);
        // Its file says that somebody is signed in, and it has said itself that nobody is.
        let old = Kin { signed_in: Some(true), ..out.clone() };
        is(goes(&old, true, &[&old], Ok(()), true), Ok(()), &["sign in true"]);
        is(goes(&old, false, &[&old], Ok(()), true), Ok(()), &[]);
    }
}
