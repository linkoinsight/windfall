//! The Agent Client Protocol: Antigravity (Gemini), Copilot, Grok Build, Goose, OpenCode and whoever else speaks it, also one the person
//! names themselves. They come with instructions and tools of their own, so they are slower, and a script is handed over only when it is whole.
//!
//! Our tool reaches them through the [`crate::door`]. What they can choose from (model, thought, whether they ask first) they describe
//! themselves, with the same few categories for all.
use crate::child::{Child, How};
use crate::pieces::{self, level, note, why_from};
use crate::rpc::{Came, Rpc};
use crate::talk::{Out, Tongue, Turn, own_folder};
use crate::{Event, Limit, Message, Part, Start, StepState, Thought, Why, door, mcp};
use crate::pieces::STOPPED;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::text::one_line;
use wf_base::{arr, obj};

/// Those that are taken when nobody chose, in this order, where they are offered: the small quick ones of their makers. As in 0.17.
const QUICKEST: [&str; 3] = ["gemini-helium", "gemini-4-hydrogen", "gpt-6-luna"];
/// The ways of working in which it asks before it does something, by the names they go by.
const ASKS_FIRST: [&str; 4] = ["default", "approve", "ask", "read-only"];

const WAKES: Duration = Duration::from_secs(90);
const SILENT: Duration = Duration::from_secs(240);
const SILENT_AT_WORK: Duration = Duration::from_secs(75 * 60);
/// So long after its last word, when it has said what that cost, nothing more comes. Some are then busy with themselves for 4 to 9 s more.
const HEARD_OUT: Duration = Duration::from_millis(400);
/// It has so long to take note of our answer before it is told to stop, and to stop before the next message is sent all the same.
const TAKES_NOTE: Duration = Duration::from_millis(400);
const STOPS: Duration = Duration::from_secs(3);
/// Some give up on a tool that says nothing for a while.
const ALIVE: Duration = Duration::from_secs(10);

/// The two ways in which rules are taken: as the protocol has it, in place of what it was told itself or after it, and under a maker's own name.
#[derive(Clone)]
enum Rules { InPlace, After, Of(String) }
enum Asked { Hello, Talk, Option(String, String), Prompt, Steer(Message), Quota, Other }
struct Call { id: String, guest: u64, number: Json, token: Json }
/// A turn that is over for the person and not yet for the assistant.
#[derive(Clone, Copy)]
struct Tail { prompt: i64, since: Instant, was_stopped: bool }

pub(crate) struct Acp {
    rpc: Rpc, asked: Vec<(i64, Asked)>, name: String, server: mcp::Server, script: String, rules: String, folder: PathBuf, /** The folder of the job, when it is started in another. */ job: Option<PathBuf>, door: Vec<String>, address: String,
    has_own: bool, model: Option<String>, thought: Thought, /** The thought for the message that is next. */ now: Thought, session: Option<String>, is_old: bool,
    from: Instant, is_ready: bool, sees: bool, steers: bool, tells_plan: bool, closes: bool, resumes: bool, loads: bool,
    /// Where it takes rules. Else they stand before the first message.
    takes_rules: Option<Rules>, knows_rules: bool,
    options: Vec<Json>, modes: Json, models: Json, tried: Vec<(String, String)>, is_settling: bool,
    turn: Option<Turn>, prompt: Option<i64>, tail: Option<Tail>, waiting: VecDeque<Message>,
    calls: Vec<Call>, ours: Vec<String>, asks: Vec<(String, Json, Vec<Json>)>, /** Its own steps that the person was asked about. */ asked_about: Vec<String>, was_told_no: bool, /** The last turn was stopped, and it was not told anything since. */ was_stopped: bool, steps: Vec<(String, String, String)>, said_as: String, is_thinking: bool,
    heard_out: Option<Instant>, note_until: Option<Instant>, alive: Instant, count: u64, fault: Option<(Why, String)>, limits: Vec<Limit>,
}

pub(crate) fn start(s: &Start, program: &Path, address: String) -> Result<(Child, Box<dyn Tongue>), (Why, String)> {
    if s.door.is_empty() { return Err((Why::Other, "Nothing was named through which it could reach Windfall.".into())); }
    let mut folder = own_folder(&s.folder)?;
    let mut job = None;
    let (program, args) = crate::kinds::real(program, &s.kin.args).map_err(|e| (Why::NotThere, e))?;
    let ours = |v: &str| Some(v.to_string());
    let mut env = vec![(door::ADDRESS.to_string(), ours(&address)), (mcp::IN_HAND.to_string(), ours("1"))];
    // Unless they are told otherwise, these two do everything without asking.
    match s.kin.id.as_str() {
        "goose" => env.push(("GOOSE_MODE".into(), ours("approve"))),
        "opencode" if !is_old_opencode(s) => {
            // It hears of such things only from a file in the folder it is started in. That is one of ours then, and the job's is given beside it.
            let own = own_folder(Path::new(""))?.join("opencode");
            wf_base::files::write_json(&own.join(".opencode").join("opencode.json"), &settings_of_opencode()).map_err(|e| (Why::Other, format!("OpenCode could not be told to ask first: {e}")))?;
            let theirs = std::mem::replace(&mut folder, own);
            job = (!s.folder.as_os_str().is_empty()).then_some(theirs);
        }
        "opencode" => env.push(("OPENCODE_PERMISSION".into(), Some(obj! { "*": "ask", "read": obj! { "*": "allow", "*.env": "ask", "*.env.*": "ask" }, "glob": "allow", "grep": "allow", "todowrite": "allow" }.with(&format!("{}_*", mcp::SERVER), "allow").to_string()))),
        _ => {}
    }
    // A script of Node's looks for Node by name, and that is not always where Windows would find it.
    if program.file_name().is_some_and(|n| n.eq_ignore_ascii_case("node.exe")) && let Some(d) = program.parent() { env.push(("PATH".into(), Some(format!("{};{}", d.display(), std::env::var("PATH").unwrap_or_default())))); }
    let child = Child::start(&How { program: &program, args: &args, folder: &folder, env: &env, without: &pieces::is_of_an_editor, shown: None }).map_err(|e| (Why::NotThere, format!("{} did not start: {}", s.kin.name, e.message())))?;
    let mut acp = Acp::new(s, folder, address);
    if let Some(j) = &job { acp.rules.push_str(&format!("\n\nThe folder to work in is {}.", j.display())); }
    acp.job = job;
    Ok((child, Box::new(acp)))
}
/// Those before the second take it from their surroundings, and stop at a file with words in it they do not know.
fn is_old_opencode(s: &Start) -> bool { s.kin.version.as_deref().is_some_and(|v| v.starts_with("0.") || v.starts_with("1.")) }
/// The last that fits counts. Unless it is told so, it asks about nothing at all.
fn settings_of_opencode() -> Json {
    let ours = format!("{}_*", mcp::SERVER);
    let rules = [("*", "*", "ask"), ("read", "*", "allow"), ("read", "*.env", "ask"), ("read", "*.env.*", "ask"), ("glob", "*", "allow"), ("grep", "*", "allow"),
        // Without this one it has to look for each tool first, which costs a round.
        ("execute", "*", "deny"), (ours.as_str(), "*", "allow")];
    obj! { "permissions": Json::List(rules.iter().map(|(a, r, e)| obj! { "action": *a, "resource": *r, "effect": *e }).collect()) }
}

impl Acp {
    pub fn new(s: &Start, folder: PathBuf, address: String) -> Acp {
        Acp {
            rpc: Rpc::new(true), asked: Vec::new(), name: if s.kin.name.is_empty() { "The assistant".into() } else { s.kin.name.clone() }, server: mcp::of_tool(&s.tool), script: s.tool.script.clone(), rules: s.rules.clone(), folder, job: None, door: s.door.clone(), address,
            has_own: s.own_tools, model: s.model.clone(), thought: s.thought, now: s.thought, session: s.session.clone(), is_old: s.session.is_some(),
            from: Instant::now(), is_ready: false, sees: false, steers: false, tells_plan: false, closes: false, resumes: false, loads: false, takes_rules: None, knows_rules: false,
            options: Vec::new(), modes: Json::Null, models: Json::Null, tried: Vec::new(), is_settling: false,
            turn: None, prompt: None, tail: None, waiting: VecDeque::new(), calls: Vec::new(), ours: Vec::new(), asks: Vec::new(), asked_about: Vec::new(), was_told_no: false, was_stopped: false, steps: Vec::new(), said_as: String::new(), is_thinking: false,
            heard_out: None, note_until: None, alive: Instant::now(), count: 0, fault: None, limits: Vec::new(),
        }
    }
    fn ask(&mut self, what: Asked, method: &str, given: Json, o: &mut Out) -> i64 { let id = self.rpc.ask(method, given, o); self.asked.push((id, what)); id }
    fn is_asked(&self, f: impl Fn(&Asked) -> bool) -> bool { self.asked.iter().any(|(_, a)| f(a)) }
    fn session(&self) -> &str { self.session.as_deref().unwrap_or("") }
    fn is_open(&self) -> bool { self.prompt.is_some() && self.turn.as_ref().is_some_and(|t| t.ending.is_none()) }

    fn begin_talk(&mut self, o: &mut Out) {
        let (command, args) = self.door.split_first().map(|(c, a)| (c.clone(), a.to_vec())).unwrap_or_default();
        let mut p = obj! { "cwd": self.folder.to_string_lossy().into_owned(), "mcpServers": arr![obj! { "name": &self.server.name, "command": command, "args": &args[..], "env": arr![obj! { "name": door::ADDRESS, "value": &self.address }] }] };
        if let Some(j) = &self.job { p.set("additionalDirectories", arr![j.to_string_lossy().into_owned()]); }
        match &self.takes_rules {
            _ if self.rules.is_empty() => {}
            Some(Rules::Of(maker)) => { p.set("_meta", Json::map().with(maker, obj! { "systemPrompt": obj! { "append": &self.rules } })); }
            Some(way) => { p.set("systemPrompt", obj! { "mode": if matches!(way, Rules::InPlace) && !self.has_own { "override" } else { "append" }, "content": arr![obj! { "type": "text", "text": &self.rules }] }); }
            None => {}
        }
        self.knows_rules = self.takes_rules.is_some() || self.is_old;
        match self.session.clone().filter(|_| self.is_old) {
            Some(id) if self.resumes || self.loads => { p.set("sessionId", id); self.ask(Asked::Talk, if self.resumes { "session/resume" } else { "session/load" }, p, o); }
            _ => { (self.session, self.is_old, self.knows_rules) = (None, false, self.takes_rules.is_some()); self.ask(Asked::Talk, "session/new", p, o); }
        }
    }

    fn option(&self, category: &str) -> Option<&Json> { self.options.iter().find(|o| o.get("category").text() == category && o.get("type").str().is_none_or(|t| t == "select")) }
    /// What it offers under this category, whichever way it says so, and what is set now.
    fn offered(&self, category: &str) -> (Vec<String>, String) {
        if let Some(o) = self.option(category) {
            let all = o.get("options").list().iter().flat_map(|v| if v.get("options").list().is_empty() { std::slice::from_ref(v) } else { v.get("options").list() }).filter_map(|v| v.get("value").str().map(String::from)).collect();
            return (all, o.get("currentValue").text().into());
        }
        let (j, list, id, now) = match category { "mode" => (&self.modes, "availableModes", "id", "currentModeId"), "model" => (&self.models, "availableModels", "modelId", "currentModelId"), _ => return Default::default() };
        (j.get(list).list().iter().filter_map(|m| m.get(id).str().map(String::from)).collect(), j.get(now).text().into())
    }
    /// The models by what they are and what they are called.
    fn names(&self) -> Vec<(String, String)> {
        let called = |id: &str| {
            let of = |l: &[Json], key: &str| l.iter().find(|m| m.get(key).text() == id).and_then(|m| m.get("name").str()).map(String::from);
            self.option("model").and_then(|o| { let l = o.get("options").list(); of(l, "value").or_else(|| l.iter().find_map(|g| of(g.get("options").list(), "value"))) }).or_else(|| of(self.models.get("availableModels").list(), "modelId")).unwrap_or_else(|| id.into())
        };
        self.offered("model").0.into_iter().map(|id| { let n = called(&id); (id, n) }).collect()
    }
    fn wanted(&self, category: &str) -> Option<String> {
        let (all, now) = self.offered(category);
        let first = |of: &[&str]| of.iter().find(|w| all.iter().any(|a| a == *w)).map(|w| w.to_string());
        let w = match category {
            "mode" => first(&ASKS_FIRST),
            "model" => match &self.model { Some(m) => all.contains(m).then(|| m.clone()), None if self.has_own => None, None => first(&QUICKEST) },
            _ if self.has_own && self.now == Thought::Auto => None,
            _ => level(self.now, &all.iter().map(String::as_str).collect::<Vec<_>>()),
        }?;
        (w != now && !self.tried.contains(&(category.into(), w.clone()))).then_some(w)
    }
    /// Sets one thing after the other: another model can have other levels. True when all is as it should be.
    fn settle(&mut self, o: &mut Out) -> bool {
        for category in ["mode", "model", "thought_level"] {
            let Some(w) = self.wanted(category) else { continue };
            self.tried.push((category.into(), w.clone()));
            let id = self.option(category).map(|x| x.get("id").text().to_string());
            let (way, key) = match (&id, category) { (Some(_), _) => ("session/set_config_option", "value"), (None, "mode") => ("session/set_mode", "modeId"), (None, _) => ("session/set_model", "modelId") };
            let p = obj! { "sessionId": self.session() }.with_some("configId", id).with(key, &w);
            self.ask(Asked::Option(category.into(), w), way, p, o);
            self.is_settling = true;
            return false;
        }
        self.tried.clear();
        self.is_settling = false;
        true
    }
    fn settled(&mut self, o: &mut Out) {
        if !self.settle(o) { return; }
        if !self.is_ready {
            self.is_ready = true;
            o.tell(Event::Ready { session: self.session.clone().filter(|_| self.has_own), model: Some(self.offered("model").1).filter(|m| !m.is_empty()), models: self.names() });
            if self.tells_plan { self.ask(Asked::Quota, "quota/status", Json::map(), o); }
        }
        self.go_on(o);
    }

    /// The next message, when it can hear one.
    fn go_on(&mut self, o: &mut Out) {
        if !self.is_ready || self.is_settling || self.prompt.is_some() || self.turn.as_ref().is_some_and(|t| t.ending.is_some()) { return; }
        // One that was told to stop is let finish first: what is said meanwhile it would take for more about the last thing.
        if self.tail.is_some_and(|t| t.was_stopped && t.since.elapsed() < STOPS) { return; }
        let Some(first) = self.waiting.front() else { return };
        self.now = first.thought.unwrap_or(self.thought);
        if !self.settle(o) { return; }
        let all: Vec<Message> = std::mem::take(&mut self.waiting).into();
        let mut words: Vec<&str> = all.iter().map(|m| m.text.as_str()).filter(|t| !t.is_empty()).collect();
        if !std::mem::replace(&mut self.knows_rules, true) && !self.rules.is_empty() { words.insert(0, &self.rules); }
        if std::mem::take(&mut self.was_stopped) { words.insert(0, STOPPED); }
        let mut content = vec![obj! { "type": "text", "text": words.join("\n\n") }];
        if self.sees { content.extend(all.iter().flat_map(|m| &m.pictures).map(|p| obj! { "type": "image", "mimeType": pieces::kind_of(p), "data": pieces::base64(p) })); }
        self.turn.get_or_insert_with(Turn::new).heard = Instant::now();
        (self.heard_out, self.is_thinking) = (None, false);
        self.said_as.clear();
        let p = obj! { "sessionId": self.session(), "prompt": Json::List(content) };
        self.prompt = Some(self.ask(Asked::Prompt, "session/prompt", p, o));
    }

    fn cancel(&mut self, o: &mut Out) {
        self.note_until = None;
        self.rpc.tell("session/cancel", obj! { "sessionId": self.session() }, o);
    }
    fn take_back_asks(&mut self, o: &mut Out) { for (_, id, _) in std::mem::take(&mut self.asks) { self.rpc.answer(&id, cancelled(), o); } }
    fn lose(&mut self, o: &mut Out) {
        for c in std::mem::take(&mut self.calls) {
            o.door.push((c.guest, mcp::answer(&c.number, &mcp::Result::error("It was stopped."))));
            o.tell(Event::ScriptLost { id: c.id });
        }
    }
    /// The turn is over for the person. What it still does by itself is its own business.
    fn over(&mut self, o: &mut Out) {
        self.lose(o);
        self.take_back_asks(o);
        self.heard_out = None;
        let Some(turn) = self.turn.take() else { return };
        let by_us = turn.ending.is_some_and(|e| !e.done);
        self.was_stopped |= by_us && self.prompt.is_some();
        self.asked_about.clear();
        self.was_told_no = false;
        let state = if by_us || self.fault.is_some() { StepState::Failed } else { StepState::Done };
        for (id, kind, title) in std::mem::take(&mut self.steps) { o.tell(Event::Step { id, kind, title, state }); }
        if let Some(prompt) = self.prompt.take() { self.tail = Some(Tail { prompt, since: Instant::now(), was_stopped: turn.ending.is_some() }); }
        match self.fault.take() { Some((why, t)) if turn.ending.is_none() => o.tell(Event::Failed(why, t)), _ => o.tell(Event::Over { cost: turn.cost(), by_us }) }
        if self.tells_plan && !self.is_asked(|a| matches!(a, Asked::Quota)) { self.ask(Asked::Quota, "quota/status", Json::map(), o); }
        self.go_on(o);
    }
    fn fail(&mut self, why: Why, t: String, o: &mut Out) { self.waiting.clear(); (self.turn, self.prompt) = (None, None); o.tell(Event::Failed(why, t)); o.give_up = true; }

    fn answered(&mut self, id: i64, r: Result<Json, Json>, o: &mut Out) {
        let Some(i) = self.asked.iter().position(|(n, _)| *n == id) else { return };
        let (_, what) = self.asked.remove(i);
        let fault = r.as_ref().err().map(fault);
        let r = r.unwrap_or_default();
        match (what, fault) {
            (Asked::Hello, None) => {
                let can = r.get("agentCapabilities");
                let its = can.get("sessionCapabilities");
                self.sees = can.at("promptCapabilities.image").is_true();
                self.steers = r.at("_meta.steering.supported").is_true();
                self.tells_plan = !can.get("quota").is_null();
                self.closes = !its.get("close").is_null();
                self.resumes = !its.get("resume").is_null();
                self.loads = can.get("loadSession").is_true();
                let way = its.at("systemPrompt.mode");
                self.takes_rules = if way.has("override") { Some(Rules::InPlace) } else if way.has("append") { Some(Rules::After) } else { can.get("_meta").entries().iter().find(|(_, v)| v.at("systemPrompt.append").is_true()).map(|(maker, _)| Rules::Of(maker.clone())) };
                self.begin_talk(o);
            }
            (Asked::Talk, None) => {
                if let Some(id) = r.get("sessionId").str() { self.session = Some(id.into()); }
                if self.session.is_none() { return self.fail(Why::Other, format!("{} began no talk.", self.name), o); }
                self.keep(&r);
                (self.modes, self.models) = (r.get("modes").clone(), r.get("models").clone());
                self.settled(o);
            }
            // An old talk that is no more is no reason to say nothing at all.
            (Asked::Talk, Some((Why::Other, _))) if self.is_old => { note("the old talk is not there any more"); self.is_old = false; self.begin_talk(o); }
            (Asked::Hello | Asked::Talk, Some((why, t))) => self.fail(why, t, o),
            (Asked::Option(category, w), fault) => {
                match fault {
                    None if self.option(&category).is_some() => if r.get("configOptions").is_null() { self.set_option(&category, &w); } else { self.keep(&r); },
                    None if category == "mode" => { self.modes.set("currentModeId", w); }
                    None => { self.models.set("currentModelId", w); }
                    // One that offers to ask first and then will not is not to be trusted with a computer.
                    Some(_) if category == "mode" => return self.fail(Why::Other, format!("{} could not be set to ask before it does something, so nothing was asked of it.", self.name), o),
                    // The plan does not include it, perhaps. It answers all the same.
                    Some(_) => note(format!("{category} could not be set")),
                }
                self.settled(o);
            }
            (Asked::Prompt, fault) => {
                if self.tail.is_some_and(|t| t.prompt == id) { self.tail = None; return self.go_on(o); }
                if self.prompt != Some(id) { return; }
                self.prompt = None;
                let u = r.get("usage");
                if let Some(t) = &mut self.turn && !u.is_null() { (t.read, t.read_again, t.written, t.rounds) = (pieces::count(u, "inputTokens"), pieces::count(u, "cachedReadTokens"), pieces::count(u, "outputTokens"), t.rounds.max(1)); }
                self.fault = match (fault, r.get("stopReason").text()) {
                    (Some(f), _) => Some(f),
                    (None, "refusal") => Some((Why::Refused, format!("{} does not want to do this.", self.name))),
                    (None, "cancelled") => Some((Why::Other, format!("{} stopped {}.", self.name, if self.was_told_no { "when it was told no" } else { "by itself" }))),
                    _ => None,
                };
                // Said in the middle, and it could not be told then: more of the same turn.
                if self.fault.is_none() && !self.waiting.is_empty() { return self.go_on(o); }
                self.over(o);
            }
            (Asked::Steer(m), fault) => if fault.is_some() || r.get("outcome").text() != "injected" { self.turn.get_or_insert_with(Turn::new); self.waiting.push_back(m); self.go_on(o); },
            (Asked::Quota, None) => self.plan(&r, o),
            (Asked::Quota | Asked::Other, _) => {}
        }
    }
    fn keep(&mut self, r: &Json) { if let Json::List(l) = r.get("configOptions") { self.options = l.clone(); } }
    fn set_option(&mut self, category: &str, value: &str) { for x in self.options.iter_mut().filter(|x| x.get("category").text() == category) { x.set("currentValue", value); } }

    fn plan(&mut self, r: &Json, o: &mut Out) {
        // The first pool is the plan itself; those after it are for one model, or cost money besides.
        let Some(pool) = r.get("pools").list().iter().find(|p| p.get("state").text() != "unavailable") else { return };
        let l: Vec<Limit> = pool.get("meters").list().iter().filter_map(|m| {
            let is_over = m.get("status").text() == "exceeded";
            let used = if is_over { 1.0 } else { m.get("usedPercent").num()? / 100.0 };
            Some(Limit { kind: m.get("label").str().unwrap_or("limit").to_lowercase(), used, until: m.get("resetsAt").str().and_then(wf_base::time::parse), is_over })
        }).collect();
        if !l.is_empty() && l != self.limits { self.limits = l.clone(); o.tell(Event::Plan(l)); }
    }

    /// Whether a step it tells of, or asks leave for, is our own tool. They all name it differently, so it is ours when our server is named
    /// as such, by itself, and nothing else is in the name but the tool. A command that has the word in it somewhere is not.
    fn is_ours(&self, c: &Json) -> bool {
        let is_known = |w: &str| self.server.tools.iter().any(|t| t.name == w) || ["mcp", "tool", "server", "call", "use", "from"].contains(&w.to_ascii_lowercase().as_str());
        // Some part the words with "__", and the name of the server has dashes.
        let only_us = |t: &str| { let words: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').filter(|w| !w.is_empty()).collect(); words.contains(&self.server.name.as_str()) && words.iter().all(|w| *w == self.server.name || is_known(w)) };
        [c.get("title"), c.get("name"), c.at("_meta.toolName")].iter().any(|t| t.str().is_some_and(only_us)) || {
            let has = |key: &str, is: &dyn Fn(&str) -> bool| c.get("rawInput").entries().iter().any(|(k, v)| k.to_lowercase().contains(key) && v.str().is_some_and(is));
            has("server", &|v| v == self.server.name) && has("tool", &|v| self.server.tools.iter().any(|t| t.name == v))
        }
    }

    fn updated(&mut self, u: &Json, o: &mut Out) {
        let what = u.get("sessionUpdate").text();
        match what {
            "config_option_update" => { if !self.is_settling { self.keep(u); } return; }
            "current_mode_update" => { let m = u.get("currentModeId").text(); if self.option("mode").is_some() { self.set_option("mode", m); } else if !self.modes.is_null() { self.modes.set("currentModeId", m); } return; }
            _ => {}
        }
        let id = u.get("toolCallId").text();
        let is_ours = what.starts_with("tool_call") && (self.ours.iter().any(|i| i == id) || self.is_ours(u));
        if is_ours {
            let is_done = matches!(u.get("status").text(), "completed" | "failed");
            if is_done { self.ours.retain(|i| i != id); } else if !self.ours.iter().any(|i| i == id) { self.ours.push(id.into()); }
            // It has taken note of our last answer: now it can stop.
            if is_done && self.note_until.is_some() { self.cancel(o); }
        }
        if !self.is_open() {
            // The person has had the answer. What it begins on after that nobody has asked for.
            if what == "tool_call" && !is_ours && let Some(t) = &mut self.tail && !std::mem::replace(&mut t.was_stopped, true) { self.cancel(o); }
            return;
        }
        let Some(turn) = &mut self.turn else { return };
        turn.heard = Instant::now();
        if what != "agent_thought_chunk" { self.is_thinking = false; }
        match what {
            "agent_message_chunk" => {
                let (t, id) = (u.at("content.text").text(), u.get("messageId").text());
                if t.is_empty() { return; }
                turn.first_word();
                self.heard_out = None;
                let is_new = !id.is_empty() && !self.said_as.is_empty() && id != self.said_as;
                if !id.is_empty() { self.said_as = id.into(); }
                turn.has_said = true;
                o.tell(Event::Says(if is_new { format!("\n\n{t}") } else { t.into() }));
            }
            "agent_thought_chunk" => { self.heard_out = None; if !std::mem::replace(&mut self.is_thinking, true) { o.tell(Event::Thinks); } }
            "tool_call" | "tool_call_update" => {
                (self.heard_out, turn.has_said) = (None, false);
                if is_ours { return; }
                let at = self.steps.iter().position(|s| s.0 == id);
                let kind = at.and_then(|i| self.steps.get(i)).map_or(kind_of(u), |s| kind_of_word(&s.1));
                // It has done something of its own that nobody was asked about, where it has nothing to do of its own at all. That cannot be taken
                // back, but it does not go on.
                if !self.has_own && matches!(kind, "write" | "delete" | "move" | "run") && u.get("status").text() == "completed" && !self.asked_about.iter().any(|i| i == id) {
                    let what = at.and_then(|i| self.steps.get(i)).map_or_else(|| one_line(u.get("title").text(), 100), |s| s.2.clone());
                    self.fault = Some((Why::Other, format!("{} did something by itself without asking ({what}), and was stopped.", self.name)));
                    self.cancel(o);
                    return self.over(o);
                }
                let title = one_line(u.get("title").str().unwrap_or(kind), 200);
                match u.get("status").text() {
                    s @ ("completed" | "failed") => { let (id, kind, title) = match at { Some(i) => self.steps.remove(i), None => (id.into(), kind.into(), title) }; o.tell(Event::Step { id, kind, title, state: if s == "failed" { StepState::Failed } else { StepState::Done } }); }
                    _ if at.is_none() && u.get("title").str().is_some() => { self.steps.push((id.into(), kind.into(), title.clone())); o.tell(Event::Step { id: id.into(), kind: kind.into(), title, state: StepState::Begun }); }
                    _ => {}
                }
            }
            "usage_update" => {
                let u = u.at("_meta.antigravity.turnUsage");
                // What the whole turn has come to so far.
                if !u.is_null() { turn.rounds += 1; (turn.read, turn.read_again, turn.written) = (pieces::count(u, "inputTokens"), pieces::count(u, "cachedReadTokens"), pieces::count(u, "outputTokens")); }
                if turn.has_said && self.steps.is_empty() && self.calls.is_empty() && self.asks.is_empty() { self.heard_out = Some(Instant::now()); }
            }
            _ => {}
        }
    }

    fn may(&mut self, id: Json, p: Json, o: &mut Out) {
        let c = p.get("toolCall");
        let options = p.get("options").list().to_vec();
        if !self.is_open() { return self.rpc.answer(&id, cancelled(), o); }
        if self.is_ours(c) || self.ours.iter().any(|i| i == c.get("toolCallId").text()) { return self.choose(&id, &options, true, o); }
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        self.heard_out = None;
        let name = id.to_string();
        self.asked_about.push(c.get("toolCallId").text().into());
        let title = c.get("title").str().map(String::from).or_else(|| self.steps.iter().find(|s| s.0 == c.get("toolCallId").text()).map(|s| s.2.clone())).unwrap_or_else(|| "Something of its own".into());
        o.tell(Event::May { id: name.clone(), kind: kind_of(c).into(), title: one_line(&title, 200), shown: pieces::shown(c.get("rawInput")), doubted: false });
        self.asks.push((name, id, options));
    }
    /// By what an answer means, never by what it is called. Only for this once, and where there is no such answer, no.
    fn choose(&self, id: &Json, options: &[Json], yes: bool, o: &mut Out) {
        let kind = if yes { "allow_once" } else { "reject_once" };
        let w = options.iter().find(|x| x.get("kind").text() == kind).and_then(|x| x.get("optionId").str());
        self.rpc.answer(id, w.map_or_else(cancelled, |w| obj! { "outcome": obj! { "outcome": "selected", "optionId": w } }), o);
    }

    fn called(&mut self, guest: u64, c: mcp::Call, o: &mut Out) {
        let mut no = |t: String| o.door.push((guest, mcp::answer(&c.id, &mcp::Result::error(t))));
        if !self.is_open() { return no("Not done: the job was already over.".into()); }
        let Some(whole) = c.given.get(&self.script).str() else { return no(format!("Nothing was done: it takes one text, \"{}\", and that was not there.", self.script)) };
        self.count += 1;
        let id = format!("script-{}", self.count);
        if let Some(t) = &mut self.turn { t.first_word(); t.heard = Instant::now(); }
        (self.heard_out, self.alive) = (None, Instant::now());
        self.calls.push(Call { id: id.clone(), guest, number: c.id, token: c.meta.get("progressToken").clone() });
        o.tell(Event::ScriptEnd { id, whole: whole.into() });
    }
    fn lost(&mut self, is: impl Fn(&Call) -> bool, o: &mut Out) { self.calls.retain(|c| { let gone = is(c); if gone { o.tell(Event::ScriptLost { id: c.id.clone() }); } !gone }); }
    fn waits_for_a_tool(&self) -> bool { self.calls.iter().any(|c| !c.token.is_null()) }
}

impl Tongue for Acp {
    fn begin(&mut self, o: &mut Out) {
        self.from = Instant::now();
        self.ask(Asked::Hello, "initialize", obj! { "protocolVersion": 1, "clientCapabilities": obj! { "fs": obj! { "readTextFile": false, "writeTextFile": false }, "terminal": false }, "clientInfo": obj! { "name": "windfall", "title": "Windfall", "version": env!("CARGO_PKG_VERSION") } }, o);
    }
    fn heard(&mut self, j: Json, o: &mut Out) {
        let is_of_now = |me: &Self, g: &Json| g.get("sessionId").str().is_some_and(|s| s == me.session());
        match self.rpc.came(j) {
            Came::Asked { id, method, given } if method == "session/request_permission" => if is_of_now(self, &given) { self.may(id, given, o) } else { self.rpc.answer(&id, cancelled(), o) },
            Came::Asked { id, method, .. } => { note(format!("it asked for something unknown: {}", wf_base::text::plain_name(&method))); self.rpc.refuse(&id, -32601, "Windfall does not do this.", o); }
            // While an old talk is taken up again, all of it is told once more. It is not said a second time.
            Came::Told { method, given } if method == "session/update" => if is_of_now(self, &given) && !self.is_asked(|a| matches!(a, Asked::Talk)) { self.updated(given.get("update"), o) },
            Came::Told { method, given } => if method == "quota/status_update" { self.plan(&given, o) },
            Came::Answered { id, result } => self.answered(id, result, o),
            Came::Nothing => {}
        }
    }
    fn send(&mut self, m: Message, o: &mut Out) -> Result<(), Why> {
        if self.steers && self.is_open() && m.pictures.is_empty() {
            let p = obj! { "sessionId": self.session(), "prompt": arr![obj! { "type": "text", "text": &m.text }], "_meta": obj! { "steering": obj! { "idleBehavior": "promptRequired" } } };
            self.heard_out = None;
            self.ask(Asked::Steer(m), "_session/steering", p, o);
            return Ok(());
        }
        self.turn.get_or_insert_with(Turn::new);
        self.waiting.push_back(m);
        self.go_on(o);
        Ok(())
    }
    fn at_door(&mut self, guest: u64, j: Option<Json>, o: &mut Out) {
        let Some(j) = j else { return self.lost(|c| c.guest == guest, o) };
        match self.server.hear(&j) {
            mcp::Heard::Answer(a) => o.door.push((guest, a)),
            mcp::Heard::Call(c) => self.called(guest, c, o),
            mcp::Heard::TakenBack(id) => self.lost(|c| c.guest == guest && c.number == id, o),
            mcp::Heard::Nothing => {}
        }
    }
    fn answer(&mut self, id: &str, parts: Vec<Part>, last: bool, o: &mut Out) -> Result<(), Why> {
        let i = self.calls.iter().position(|c| c.id == id).ok_or(Why::Other)?;
        let c = self.calls.remove(i);
        o.door.push((c.guest, mcp::answer(&c.number, &mcp::Result { parts, failed: false })));
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); if last { t.end(true); } }
        // Over at once for the person. The assistant is told to stop as soon as it has taken note of the answer: told before that, it would
        // write down that the script was never done.
        if last { self.note_until = Some(Instant::now() + TAKES_NOTE); self.over(o); }
        Ok(())
    }
    fn allow(&mut self, id: &str, yes: bool, _why: &str, o: &mut Out) -> Result<(), Why> {
        let i = self.asks.iter().position(|a| a.0 == id).ok_or(Why::Other)?;
        let (_, id, options) = self.asks.remove(i);
        self.choose(&id, &options, yes, o);
        self.was_told_no |= !yes;
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        Ok(())
    }
    fn stop(&mut self, o: &mut Out) {
        self.waiting.clear();
        let Some(t) = &mut self.turn else { return };
        t.ending = None;
        t.end(false);
        if self.prompt.is_some() { self.cancel(o); }
        self.over(o);
    }
    fn set(&mut self, model: Option<&str>, thought: Thought, _o: &mut Out) { (self.model, self.thought) = (model.map(String::from), thought); }
    fn afresh(&mut self, o: &mut Out) {
        self.stop(o);
        if !self.is_ready { return; }
        let old = self.session.take();
        self.was_stopped = false;
        (self.is_ready, self.is_old, self.tail, self.note_until, self.from) = (false, false, None, None, Instant::now());
        self.ours.clear();
        self.begin_talk(o);
        if let Some(id) = old.filter(|_| self.closes) { self.ask(Asked::Other, "session/close", obj! { "sessionId": id }, o); }
    }
    fn until(&self) -> Option<Instant> {
        if !self.is_ready { return Some(self.from + WAKES); }
        let its_move = self.turn.as_ref().filter(|_| self.asks.is_empty() && self.calls.is_empty());
        [self.note_until, self.tail.filter(|t| t.was_stopped && !self.waiting.is_empty()).map(|t| t.since + STOPS), self.heard_out.map(|t| t + HEARD_OUT), self.waits_for_a_tool().then(|| self.alive + ALIVE),
            its_move.map(|t| t.heard + if self.has_own { SILENT_AT_WORK } else { SILENT })].into_iter().flatten().min()
    }
    fn late(&mut self, o: &mut Out) {
        let now = Instant::now();
        if !self.is_ready { return self.fail(Why::Other, format!("{} did not wake up.", self.name), o); }
        if self.note_until.is_some_and(|t| now >= t) { return self.cancel(o); }
        if self.heard_out.is_some_and(|t| now >= t + HEARD_OUT) { return self.over(o); }
        if self.waits_for_a_tool() && now >= self.alive + ALIVE {
            self.alive = now;
            self.count += 1;
            for c in self.calls.iter().filter(|c| !c.token.is_null()) { o.door.push((c.guest, obj! { "jsonrpc": "2.0", "method": "notifications/progress", "params": obj! { "progressToken": c.token.clone(), "progress": self.count as i64 } })); }
            return;
        }
        // It would not stop. Most take the next message all the same.
        if self.tail.is_some_and(|t| t.was_stopped && now >= t.since + STOPS) && !self.waiting.is_empty() { return self.go_on(o); }
        self.waiting.clear();
        if self.turn.is_some() { self.fault = Some((Why::Busy, format!("{} has not said anything for a long time.", self.name))); self.over(o); }
        o.give_up = true;
    }
    fn gone(&mut self, last: &str, o: &mut Out) {
        if self.is_ready && self.turn.is_none() { return; }
        let t = one_line(last.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(""), 300);
        self.waiting.clear();
        self.turn.get_or_insert_with(Turn::new);
        if self.fault.is_none() { self.fault = Some((why_from(&t), if t.is_empty() { format!("{} has ended by itself.", self.name) } else { t })); }
        self.over(o);
    }
}

fn cancelled() -> Json { obj! { "outcome": obj! { "outcome": "cancelled" } } }
fn kind_of(c: &Json) -> &'static str { match c.get("kind").text() { "read" | "search" => "read", "edit" => "write", "delete" => "delete", "move" => "move", "execute" => "run", "fetch" => "web", _ => "other" } }
fn kind_of_word(k: &str) -> &'static str { ["read", "write", "delete", "move", "run", "web"].into_iter().find(|w| *w == k).unwrap_or("other") }
fn fault(e: &Json) -> (Why, String) {
    let more = e.get("data");
    let more = more.str().or(more.get("details").str()).or(more.get("message").str()).unwrap_or("");
    let t = one_line(e.get("message").text(), 300);
    let t = if (t.is_empty() || t.eq_ignore_ascii_case("internal error")) && !more.is_empty() { one_line(more, 300) } else { t };
    let why = match e.get("code").int() { Some(-32000) => Why::SignedOut, Some(-32003) => Why::PlanUsedUp, _ => match why_from(&t) { Why::Other => why_from(more), w => w } };
    (why, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::{Player, answers, in_short, say};
    use crate::{Brain, Kin, Tool, talk};
    use std::io::{BufRead, Write};
    use std::process::{Command, Stdio};
    use std::sync::mpsc::{Receiver, channel};

    fn a_start() -> Start { Start { kin: Kin { id: "pretend".into(), name: "Pretend".into(), ..Kin::default() }, rules: "Be quick.".into(), folder: std::env::temp_dir(), tool: Tool { name: "windfall".into(), about: "Does it.".into(), script: "script".into(), ..Tool::default() }, door: door::tests::command(), ..Start::default() } }

    #[test]
    fn a_kept_talk_with_antigravity() {
        let kept = include_str!("../tests/data/antigravity-turns.txt").replace("windfall-0-18-0", mcp::SERVER);
        let mut n = 0;
        // The first is answered and gone on with, the second ends the turn.
        let mut on = |e: &Event, t: &mut dyn Tongue, o: &mut Out| { if matches!(e, Event::ScriptEnd { .. }) { n += 1; } answers(n == 2)(e, t, o) };
        let s = Start { model: Some("gemini-4-hydrogen".into()), ..a_start() };
        let mut p = Player::new(Box::new(Acp::new(&s, "C:\\empty".into(), "a/b".into())), &mut on);
        p.play(&kept, vec![say("Element 14 is Save. Click Save."), say("Element 15 is Close. Click Close.")]);
        assert_eq!(in_short(&p.told), ["ready", "thinks", "step read File ../../../../../../../../../../../.gemini/antigravity-cli/mcp/windfall/windfall.json Begun", "step read File ../../../../../../../../../../../.gemini/antigravity-cli/mcp/windfall/windfall.json Failed",
            "whole click(14)", "says Done.", "over by_us=false rounds=3", "whole click(15)", "over by_us=false rounds=1"]);
        assert_eq!((p.door.len(), p.door[1].at("result.content.0.text").text(), p.gave_up), (2, "All steps done.", false));
        let Some(Event::Over { cost, .. }) = p.told.iter().find(|e| matches!(e, Event::Over { .. })) else { panic!() };
        assert_eq!((cost.read, cost.read_again, cost.written), (22926, 32018, 901));
        let Some(Event::Ready { model, session: None, .. }) = p.told.first() else { panic!("{:?}", p.told) };
        assert_eq!(model.as_deref(), Some("gemini-4-hydrogen"));
    }

    /// An assistant of this kind, as badly behaved as asked for. It starts our tool the way the true ones do.
    #[test]
    #[ignore = "is started by the others"]
    #[allow(clippy::zombie_processes, reason = "what it starts is in one job with it")]
    fn pretend() {
        if std::env::var_os("WF_PRETEND").is_none() { return; }
        let (tell, heard) = channel::<(bool, String)>();
        let read = |is_tool: bool, from: Box<dyn std::io::Read + Send>| { let tell = tell.clone(); std::thread::spawn(move || for l in std::io::BufReader::new(from).lines() { let Ok(l) = l else { break }; if l.starts_with('{') && tell.send((is_tool, l)).is_err() { break; } }); };
        read(false, Box::new(std::io::stdin()));
        let say = |j: Json| { let mut o = std::io::stdout(); let _ = o.write_all(format!("{j}\n").as_bytes()); let _ = o.flush(); };
        let update = |u: Json| say(obj! { "jsonrpc": "2.0", "method": "session/update", "params": obj! { "sessionId": "s", "update": u } });
        let chunk = |t: &str| update(obj! { "sessionUpdate": "agent_message_chunk", "content": obj! { "type": "text", "text": t } });
        let options = |mode: &str| arr![obj! { "id": "m", "category": "mode", "type": "select", "currentValue": mode, "options": arr![obj! { "value": "yolo" }, obj! { "value": "default" }] }];
        let ours = |status: &str| obj! { "toolCallId": "t1", "title": format!("{}__windfall", mcp::SERVER), "status": status, "kind": "other" };
        let (mut tool, mut prompt, mut new, mut what, mut noted) = (None, Json::Null, Json::Null, String::new(), false);
        while let Ok((is_tool, l)) = heard.recv() {
            let j = Json::parse(&l).unwrap();
            let (id, given) = (j.get("id").clone(), j.get("params"));
            let is = |r: Json| say(obj! { "jsonrpc": "2.0", "id": id.clone(), "result": r });
            let call = |to: &mut Option<std::process::ChildStdin>, n: i64, method: &str, p: Json| { let _ = to.as_mut().unwrap().write_all(format!("{}\n", obj! { "jsonrpc": "2.0", "id": n, "method": method, "params": p }).as_bytes()); };
            let end = |prompt: &Json, why: &str| say(obj! { "jsonrpc": "2.0", "id": prompt.clone(), "result": obj! { "stopReason": why } });
            if is_tool {
                match id.int() {
                    Some(1) => call(&mut tool, 2, "tools/list", Json::map()),
                    Some(2) => { assert_eq!(j.at("result.tools.0.name").text(), "windfall"); say(obj! { "jsonrpc": "2.0", "id": new.clone(), "result": obj! { "sessionId": "s", "configOptions": options("yolo") } }); }
                    // The answer to a script. It takes a while to take note of it.
                    Some(3) => { std::thread::sleep(Duration::from_millis(30)); noted = true; update(ours("completed").with("sessionUpdate", "tool_call_update")); if j.at("result.isError").is_true() { chunk(j.at("result.content.0.text").text()); end(&prompt, "end_turn"); } }
                    _ => {}
                }
                continue;
            }
            match (j.get("method").text(), id.str().unwrap_or("")) {
                ("initialize", _) => is(obj! { "protocolVersion": 1, "agentCapabilities": obj! { "quota": Json::map(), "sessionCapabilities": obj! { "systemPrompt": obj! { "mode": obj! { "override": Json::map() } } } }, "_meta": obj! { "steering": obj! { "supported": true } } }),
                ("session/new", _) => {
                    assert_eq!((given.at("systemPrompt.mode").text(), given.at("systemPrompt.content.0.text").text()), ("override", "Be quick."));
                    new = id.clone();
                    let s = given.at("mcpServers.0");
                    let mut c = Command::new(s.get("command").text());
                    c.args(s.get("args").list().iter().map(|a| a.text().to_string()));
                    for e in s.get("env").list() { c.env(e.get("name").text(), e.get("value").text()); }
                    let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
                    read(true, Box::new(c.stdout.take().unwrap()));
                    tool = c.stdin.take();
                    call(&mut tool, 1, "initialize", obj! { "protocolVersion": "2025-06-18" });
                }
                ("session/set_config_option", _) => is(obj! { "configOptions": options(given.get("value").text()) }),
                ("quota/status", _) => is(obj! { "pools": arr![obj! { "label": "Plan", "state": "ok", "meters": arr![obj! { "label": "5h", "usedPercent": 40, "status": "ok", "resetsAt": "2026-12-30T10:00:00Z" }] }] }),
                ("session/prompt", _) => {
                    (prompt, what, noted) = (id.clone(), given.at("prompt.0.text").text().into(), false);
                    match what.as_str() {
                        "delete" => say(obj! { "jsonrpc": "2.0", "id": "p", "method": "session/request_permission", "params": obj! { "sessionId": "s", "toolCall": obj! { "toolCallId": "t9", "title": format!("del windfall & echo {}", mcp::SERVER), "kind": "execute", "rawInput": obj! { "command": "del x" } }, "options": arr![obj! { "optionId": "always", "kind": "allow_always" }, obj! { "optionId": "once", "kind": "allow_once" }, obj! { "optionId": "no", "kind": "reject_once" }] } }),
                        "ask me" | "never" => chunk("so far"),
                        "by itself" => { let step = |s: &str| obj! { "sessionUpdate": "tool_call_update", "toolCallId": "t8", "title": "del x", "kind": "execute", "status": s }; update(step("in_progress")); update(step("completed")); chunk("Deleted."); }
                        "signed out" => say(obj! { "jsonrpc": "2.0", "id": id.clone(), "error": obj! { "code": -32000, "message": "Authentication required" } }),
                        _ => say(obj! { "jsonrpc": "2.0", "id": "q", "method": "session/request_permission", "params": obj! { "sessionId": "s", "toolCall": ours("pending"), "options": arr![obj! { "optionId": "once", "kind": "allow_once" }] } }),
                    }
                }
                ("_session/steering", _) => { chunk(&format!(", {}", given.at("prompt.0.text").text())); is(obj! { "outcome": "injected" }); end(&prompt, "end_turn"); }
                ("session/cancel", _) => if what != "never" { chunk(if noted { "I took note" } else { "I took no note" }); end(&prompt, "cancelled"); },
                ("", "p") if j.at("result.outcome.optionId").text() == "no" => end(&prompt, "cancelled"),
                ("", "p") => { chunk(&j.at("result.outcome").to_string()); end(&prompt, "end_turn"); }
                ("", "q") => {
                    assert_eq!(j.at("result.outcome.optionId").text(), "once");
                    update(ours("in_progress").with("sessionUpdate", "tool_call"));
                    let (name, words) = if what == "old" { ("desktop_act_batch", obj! { "actions": 1 }) } else { ("windfall", obj! { "script": &what }) };
                    call(&mut tool, 3, "tools/call", obj! { "name": name, "arguments": words });
                }
                _ => is(Json::map()),
            }
        }
    }

    fn begin() -> (talk::Talk, Receiver<Event>) {
        let program = std::env::current_exe().unwrap();
        let (s, address) = (a_start(), door::Address::new());
        let child = Child::start(&How { program: &program, args: &["acp::tests::pretend", "--exact", "--nocapture", "--ignored"].map(String::from), folder: &s.folder, env: &[("WF_PRETEND".into(), Some("acp".into()))], without: &|_| false, shown: None }).unwrap();
        let (tell, heard) = channel();
        let core = talk::with_child("pretend", child, Box::new(Acp::new(&s, s.folder.clone(), address.text())), Box::new(move |e| { let _ = tell.send(e); })).unwrap();
        address.open(&core).unwrap();
        (talk::Talk(core), heard)
    }
    fn until(heard: &Receiver<Event>, is: impl Fn(&Event) -> bool) -> Vec<Event> { let mut all = Vec::new(); loop { let e = heard.recv_timeout(Duration::from_secs(15)).unwrap_or_else(|_| panic!("nothing more after {all:?}")); let done = is(&e); all.push(e); if done { return all; } } }
    fn is_over(e: &Event) -> bool { matches!(e, Event::Over { .. } | Event::Failed(..)) }
    fn message(t: &str) -> Message { Message { text: t.into(), ..Message::default() } }
    fn one(t: &talk::Talk, heard: &Receiver<Event>, words: &str) -> Vec<String> { t.send(message(words)).unwrap(); in_short(&until(heard, is_over)) }

    #[test]
    fn a_whole_talk_with_our_tool_at_the_door() {
        let (t, heard) = begin();
        // Said before it is ready.
        t.send(message("open(1)")).unwrap();
        let told = until(&heard, |e| matches!(e, Event::ScriptEnd { .. }));
        let Some(Event::ScriptEnd { id, whole }) = told.last() else { panic!() };
        assert_eq!((whole.as_str(), &in_short(&told)[..1]), ("open(1)", &["ready".to_string()][..]));
        let from = Instant::now();
        t.answer(id, vec![Part::Text("ok".into())], true).unwrap();
        assert_eq!(in_short(&until(&heard, is_over)), ["over by_us=false rounds=0"]);
        println!("over after {:?}", from.elapsed());
        assert_eq!(t.answer(id, Vec::new(), true), Err(Why::Other));
        // The next is not mixed up with what is left of the last, and what it says while it stops is not told.
        assert_eq!(one(&t, &heard, "signed out"), ["failed SignedOut Authentication required"]);
        // It does something of its own and asks nobody.
        assert_eq!(one(&t, &heard, "by itself"), ["step run del x Begun", "step run del x Failed", "failed Other Pretend did something by itself without asking (del x), and was stopped."]);
        // A tool of an older Windfall, which it still knows of somewhere.
        let told = one(&t, &heard, "old");
        assert!(matches!(&told[..], [says, over] if says.contains("There is no tool \"desktop_act_batch\"") && says.contains("nothing was done") && over.starts_with("over")), "{told:?}");
        t.end();
        until(&heard, |e| matches!(e, Event::Gone));
    }
    #[test]
    fn it_asks_is_steered_and_is_stopped() {
        let (t, heard) = begin();
        // It has our name in it and is not ours. Only for this once.
        t.send(message("delete")).unwrap();
        let told = until(&heard, |e| matches!(e, Event::May { .. }));
        let Some(Event::May { id, kind, shown, .. }) = told.last() else { panic!() };
        assert_eq!((kind.as_str(), &shown[..]), ("run", &[("command".to_string(), "del x".to_string())][..]));
        assert!(told.iter().any(|e| matches!(e, Event::Plan(l) if l[0].used == 0.4 && l[0].until == wf_base::time::parse("2026-12-30T10:00:00Z") && l[0].until.is_some())), "{told:?}");
        t.allow(id, true, "").unwrap();
        assert_eq!(in_short(&until(&heard, is_over)), [r#"says {"outcome":"selected","optionId":"once"}"#, "over by_us=false rounds=0"]);
        assert_eq!(t.allow(id, true, ""), Err(Why::Other));
        t.send(message("delete")).unwrap();
        let told = until(&heard, |e| matches!(e, Event::May { .. }));
        let Some(Event::May { id, .. }) = told.last() else { panic!() };
        t.allow(id, false, "").unwrap();
        assert_eq!(in_short(&until(&heard, is_over)), ["failed Other Pretend stopped when it was told no."]);
        // Something is said in the middle.
        t.send(message("ask me")).unwrap();
        until(&heard, |e| matches!(e, Event::Says(_)));
        assert_eq!(one(&t, &heard, "faster"), ["says , faster", "over by_us=false rounds=0"]);
        // It is stopped, does not end, and is spoken to all the same.
        t.send(message("never")).unwrap();
        until(&heard, |e| matches!(e, Event::Says(_)));
        let from = Instant::now();
        t.stop();
        assert_eq!(in_short(&until(&heard, is_over)), ["over by_us=true rounds=0"]);
        assert!(from.elapsed() < Duration::from_millis(200), "{:?}", from.elapsed());
        t.send(message("open(2)")).unwrap();
        let told = until(&heard, |e| matches!(e, Event::ScriptEnd { .. }));
        assert!((2500..6000).contains(&from.elapsed().as_millis()), "{:?}", from.elapsed());
        // It is stopped while a script runs: nobody waits for that any more.
        t.stop();
        assert_eq!(in_short(&until(&heard, is_over)), ["lost", "over by_us=true rounds=0"]);
        let Some(Event::ScriptEnd { id, .. }) = told.last() else { panic!() };
        assert_eq!(t.answer(id, Vec::new(), true), Err(Why::Other));
        // Forgets, and is ready again. The old way in stays open.
        t.afresh();
        assert!(matches!(until(&heard, |e| matches!(e, Event::Ready { .. })).last(), Some(Event::Ready { .. })));
    }
    #[test]
    fn who_does_not_know_the_word() {
        let (core, address) = (begin().0, door::Address::new());
        let text = address.text();
        address.open(&core.0).unwrap();
        let knock = |address: String| {
            let c = door::tests::command();
            let mut c = Command::new(&c[0]).args(&c[1..]).env(door::ADDRESS, address).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
            c.stdin.take().unwrap().write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n").unwrap();
            let out = String::from_utf8_lossy(&c.wait_with_output().unwrap().stdout).into_owned();
            out.lines().filter(|l| l.starts_with('{')).map(String::from).collect::<Vec<_>>()
        };
        let (name, word) = text.split_once('/').unwrap();
        assert_eq!(knock(format!("{name}/{}", "0".repeat(word.len()))), Vec::<String>::new());
        assert_eq!(knock(format!("{}/{word}", "0".repeat(name.len()))), Vec::<String>::new());
        assert_eq!(knock(text.clone()), [r#"{"jsonrpc":"2.0","id":7,"result":{}}"#]);
        core.end();
        core.0.over.rest(Duration::from_secs(5));
        assert_eq!(knock(text), Vec::<String>::new());
    }
}
