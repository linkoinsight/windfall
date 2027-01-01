//! Codex, through the "app-server" of the person's own copy. It hands over a script only when all of it is written.
//!
//! In a talk of its own kind (`isolatedDynamicTools`) it leaves its long instructions and its own tools out, which makes it three times as
//! quick. After the last answer the turn is broken off, so that there is no closing word to wait for.
use crate::child::{Child, How};
use crate::pieces::{self, level, note, why_from};
use crate::rpc::{Came, Rpc};
use crate::talk::{Out, Tongue, Turn, own_folder};
use crate::{Event, Limit, Message, Part, Start, StepState, Thought, Why};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::text::one_line;
use wf_base::{arr, obj};

/// What is asked for when nobody chose. Measured on 30 December 2026 on a free plan: a click in 0.9 s at the level "low".
const QUICKEST: &str = "gpt-6-luna";
/// It starts slowly: Windows needs some 3 s for the 412 MB of it, and more the first time.
const WAKES: Duration = Duration::from_secs(90);
const SILENT: Duration = Duration::from_secs(180);
const SILENT_AT_WORK: Duration = Duration::from_secs(75 * 60);
const STOPS: Duration = Duration::from_secs(4);

enum Asked { Hello, Account, Talk, Turn, Steer(Message), Other }
struct Call { id: String, request: Json, is_answered: bool }
struct Ask { id: String, request: Json, kind: Wants, given: Json }
enum Wants { Command, OldCommand, Permissions }

pub(crate) struct Codex {
    rpc: Rpc, asked: Vec<(i64, Asked)>, tool: crate::Tool, rules: String, folder: PathBuf, has_own: bool, /** Servers of the person's that are left out of the talk. */ left_out: Vec<String>,
    model: Option<String>, is_chosen: bool, thought: Thought, resume: Option<String>,
    from: Instant, thread: Option<String>, turn_id: Option<String>, turn: Option<Turn>, waiting: VecDeque<Message>,
    calls: Vec<Call>, asks: Vec<Ask>, steps: Vec<(String, String, String)>, fault: Option<(Why, String)>, limits: Vec<Limit>,
    /// All it has read, read again and written in this talk so far.
    counted: [u64; 3],
}

pub(crate) fn start(s: &Start, program: &Path) -> Result<(Child, Box<dyn Tongue>), (Why, String)> {
    let folder = own_folder(&s.folder)?;
    let without = |name: &str| pieces::is_of_an_editor(name) || name.starts_with("CODEX_") && name != "CODEX_HOME" || name == "RUST_LOG";
    let (program, args) = crate::kinds::real(program, &["app-server".into()]).map_err(|e| (Why::NotThere, e))?;
    let child = Child::start(&How { program: &program, args: &args, folder: &folder, env: &[(crate::mcp::IN_HAND.into(), Some("1".into()))], without: &without, shown: None }).map_err(|e| (Why::NotThere, format!("Codex did not start: {}", e.message())))?;
    let mut codex = Codex::new(s, folder);
    // The Windfall the person has linked to it themselves would be a second pair of hands. And in quick work nothing of theirs is waited for.
    codex.left_out = crate::kinds::servers_of_codex().into_iter().filter(|n| !s.own_tools || crate::kinds::is_our_name(n)).collect();
    Ok((child, Box::new(codex)))
}

impl Codex {
    pub fn new(s: &Start, folder: PathBuf) -> Codex {
        Codex {
            rpc: Rpc::new(false), asked: Vec::new(), tool: s.tool.clone(), rules: s.rules.clone(), folder, has_own: s.own_tools, left_out: Vec::new(),
            model: s.model.clone().or_else(|| (!s.own_tools).then(|| QUICKEST.into())), is_chosen: s.model.is_some(), thought: s.thought, resume: s.session.clone(),
            from: Instant::now(), thread: None, turn_id: None, turn: None, waiting: VecDeque::new(), calls: Vec::new(), asks: Vec::new(), steps: Vec::new(), fault: None, limits: Vec::new(), counted: [0; 3],
        }
    }
    fn ask(&mut self, what: Asked, method: &str, given: Json, o: &mut Out) { let id = self.rpc.ask(method, given, o); self.asked.push((id, what)); }

    /// A talk of our own, with our rules in place of its own and only our tool; or, for a big job, an ordinary one with ours beside its own.
    fn begin_talk(&mut self, o: &mut Out) {
        let schema = crate::mcp::of_tool(&self.tool).tools.pop().map(|t| t.schema).unwrap_or_default();
        let tools = arr![obj! { "type": "function", "name": &self.tool.name, "description": &self.tool.about, "inputSchema": schema }];
        let mut p = obj! { "cwd": self.folder.to_string_lossy().into_owned(), "dynamicTools": tools };
        if let Some(m) = &self.model { p.set("model", m); }
        if !self.left_out.is_empty() { p.set("config", self.left_out.iter().fold(Json::map(), |c, n| c.with(&if n.contains(['.', ' ']) { format!("mcp_servers.\"{n}\".enabled") } else { format!("mcp_servers.{n}.enabled") }, false))); }
        if self.has_own {
            // Where it may only look by itself, it asks about everything that changes something; with "workspace-write" it would ask about nothing in the folder.
            // Asking about every single command ("untrusted") is no longer there. Checked 31 December 2026.
            p.set("approvalPolicy", "on-request").set("sandbox", "read-only").set("developerInstructions", &self.rules);
            if let Some(id) = &self.resume { p.set("threadId", id); return self.ask(Asked::Talk, "thread/resume", p, o); }
        } else {
            p.set("approvalPolicy", "never").set("sandbox", "read-only").set("ephemeral", true).set("environments", arr![]).set("isolatedDynamicTools", true)
                .set("baseInstructions", &self.rules).set("developerInstructions", "Be brief.");
        }
        self.ask(Asked::Talk, "thread/start", p, o);
    }

    fn input(m: &Message) -> Json {
        let mut all: Vec<Json> = m.pictures.iter().map(|p| obj! { "type": "image", "url": pieces::data_url(p) }).collect();
        if !m.text.is_empty() || all.is_empty() { all.push(obj! { "type": "text", "text": &m.text }); }
        Json::List(all)
    }
    fn put(&mut self, m: Message, o: &mut Out) {
        let Some(thread) = self.thread.clone() else { self.waiting.push_back(m); return };
        self.turn.get_or_insert_with(Turn::new).heard = Instant::now();
        if let Some(turn) = &self.turn_id {
            let p = obj! { "threadId": thread, "expectedTurnId": turn, "input": Self::input(&m) };
            return self.ask(Asked::Steer(m), "turn/steer", p, o);
        }
        // It has been told to begin and has not said under which name.
        if self.asked.iter().any(|(_, a)| matches!(a, Asked::Turn)) { self.waiting.push_back(m); return; }
        let mut p = obj! { "threadId": thread, "input": Self::input(&m), "summary": "none" };
        let thought = m.thought.unwrap_or(self.thought);
        if let Some(l) = level(thought, &["low", "medium", "high"]).filter(|_| !self.has_own || thought != Thought::Auto) { p.set("effort", l); }
        if let Some(model) = &self.model { p.set("model", model); }
        self.ask(Asked::Turn, "turn/start", p, o);
    }
    fn go_on(&mut self, o: &mut Out) {
        if self.thread.is_none() || self.turn.as_ref().is_some_and(|t| t.ending.is_some()) { return; }
        for m in std::mem::take(&mut self.waiting) { self.put(m, o); }
    }
    fn press(&mut self, o: &mut Out) {
        // Without the name of the turn it is pressed as soon as that is there.
        let (Some(thread), Some(turn)) = (&self.thread, &self.turn_id) else { return };
        let p = obj! { "threadId": thread, "turnId": turn };
        if let Some(e) = self.turn.as_mut().and_then(|t| t.ending.as_mut()) { e.pressed = true; }
        self.ask(Asked::Other, "turn/interrupt", p, o);
    }
    fn lose(&mut self, o: &mut Out) {
        for c in std::mem::take(&mut self.calls) {
            if c.is_answered { continue; }
            self.rpc.answer(&c.request, said("It was stopped.", false), o);
            o.tell(Event::ScriptLost { id: c.id });
        }
    }
    fn over(&mut self, o: &mut Out) {
        self.lose(o);
        for (id, kind, title) in std::mem::take(&mut self.steps) { o.tell(Event::Step { id, kind, title, state: StepState::Failed }); }
        self.asks.clear();
        self.turn_id = None;
        let Some(turn) = self.turn.take() else { return };
        let by_us = turn.ending.is_some_and(|e| !e.done);
        match self.fault.take() { Some((why, t)) if turn.ending.is_none() => o.tell(Event::Failed(why, t)), _ => o.tell(Event::Over { cost: turn.cost(), by_us }) }
        self.go_on(o);
    }

    fn answered(&mut self, id: i64, r: Result<Json, Json>, o: &mut Out) {
        let Some(i) = self.asked.iter().position(|(n, _)| *n == id) else { return };
        let (_, what) = self.asked.remove(i);
        let fault = r.as_ref().err().map(|e| one_line(e.get("message").text(), 300));
        let r = r.unwrap_or_default();
        match (what, fault) {
            (Asked::Hello, None) => {
                self.rpc.tell("initialized", Json::Null, o);
                self.ask(Asked::Account, "account/read", obj! { "refreshToken": false }, o);
                self.begin_talk(o);
            }
            (Asked::Account, None) => if r.get("account").is_null() && r.get("requiresOpenaiAuth").is_true() { self.fail(Why::SignedOut, "Nobody is signed in to Codex.".into(), o); o.give_up = true; },
            (Asked::Talk, None) => {
                if !self.has_own && !r.get("isolatedDynamicTools").is_true() { note("this Codex is older and brings its own instructions along: it will be slow"); }
                self.thread = r.at("thread.id").str().map(String::from);
                if self.thread.is_none() { self.fail(Why::Other, "Codex began no talk.".into(), o); o.give_up = true; return; }
                o.tell(Event::Ready { session: self.thread.clone().filter(|_| self.has_own), model: r.get("model").str().map(String::from).or(self.model.clone()), models: Vec::new() });
                self.go_on(o);
            }
            // Our own choice is not on every plan. Then it is what the person has set in Codex.
            (Asked::Talk, Some(why)) => if self.model.is_some() && !self.is_chosen && self.resume.is_none() { note("Codex does not have the quick model"); self.model = None; self.begin_talk(o); } else { self.fail(why_from(&why), why, o); o.give_up = true; },
            (Asked::Turn, None) => {
                // The turn can be over before the answer to the question that began it is here.
                if self.turn.is_none() { return; }
                self.turn_id = r.at("turn.id").str().map(String::from).or(self.turn_id.take());
                if self.turn.as_ref().is_some_and(|t| t.ending.is_some()) { self.press(o); } else { self.go_on(o); }
            }
            (Asked::Turn, Some(why)) => { self.fault = Some((why_from(&why), why)); self.over(o); }
            (Asked::Steer(m), Some(_)) => { self.waiting.push_back(m); self.turn.get_or_insert_with(Turn::new); if self.turn_id.is_none() { self.go_on(o); } }
            (Asked::Hello, Some(why)) => { self.fail(why_from(&why), why, o); o.give_up = true; }
            _ => {}
        }
    }
    fn fail(&mut self, why: Why, t: String, o: &mut Out) { self.waiting.clear(); self.turn = None; o.tell(Event::Failed(why, t)); }

    fn asked_of_us(&mut self, id: Json, method: &str, p: Json, o: &mut Out) {
        let is_ours = p.get("threadId").str().is_none_or(|t| Some(t) == self.thread.as_deref());
        let is_open = is_ours && self.turn.as_ref().is_some_and(|t| t.ending.is_none());
        match method {
            "item/tool/call" => {
                let tool = p.get("tool").text();
                if tool != self.tool.name { return self.rpc.answer(&id, said(&crate::mcp::of_tool(&self.tool).unknown(tool), false), o); }
                if !is_open { return self.rpc.answer(&id, said("Not done: the job was already over.", false), o); }
                let Some(whole) = p.get("arguments").get(&self.tool.script).str() else { return self.rpc.answer(&id, said(&format!("Nothing was done: it takes one text, \"{}\", and that was not there.", self.tool.script), false), o) };
                let name = p.get("callId").str().map_or_else(|| id.to_string(), String::from);
                if let Some(t) = &mut self.turn { t.first_word(); }
                self.calls.push(Call { id: name.clone(), request: id, is_answered: false });
                o.tell(Event::ScriptEnd { id: name, whole: whole.into() });
            }
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" | "item/permissions/requestApproval" | "applyPatchApproval" | "execCommandApproval" => {
                let (kind, what) = match method { "item/permissions/requestApproval" => (Wants::Permissions, "other"), "applyPatchApproval" => (Wants::OldCommand, "write"), "execCommandApproval" => (Wants::OldCommand, "run"), "item/fileChange/requestApproval" => (Wants::Command, "write"), _ => (Wants::Command, "run") };
                let a = Ask { id: id.to_string(), request: id, kind, given: p.get("permissions").clone() };
                if !is_open { return self.decide(a, false, o); }
                let mut shown = pieces::shown(&p);
                shown.retain(|(k, _)| matches!(k.as_str(), "command" | "cwd" | "reason" | "grantRoot" | "permissions" | "changes" | "fileChanges" | "networkApprovalContext"));
                let title = p.get("command").str().map(String::from).or_else(|| self.steps.iter().find(|s| s.0 == p.get("itemId").text()).map(|s| s.2.clone())).or_else(|| p.get("reason").str().map(String::from)).unwrap_or_else(|| "Change files".into());
                o.tell(Event::May { id: a.id.clone(), kind: what.into(), title: one_line(&title, 200), shown, doubted: !p.get("networkApprovalContext").is_null() });
                self.asks.push(a);
            }
            "mcpServer/elicitation/request" => self.rpc.answer(&id, obj! { "action": "decline" }, o),
            "item/tool/requestUserInput" => self.rpc.answer(&id, obj! { "answers": Json::map() }, o),
            "currentTime/read" => self.rpc.answer(&id, obj! { "currentTimeAt": (wf_base::time::now() / 1000.0) as i64 }, o),
            other => { note(format!("Codex asked for something unknown: {}", wf_base::text::plain_name(other))); self.rpc.refuse(&id, -32601, "Windfall does not do this.", o); }
        }
    }
    fn decide(&self, a: Ask, yes: bool, o: &mut Out) {
        let r = match (a.kind, yes) {
            (Wants::Command, _) => obj! { "decision": if yes { "accept" } else { "decline" } },
            (Wants::OldCommand, _) => obj! { "decision": if yes { "approved" } else { "denied" } },
            (Wants::Permissions, true) => obj! { "permissions": a.given, "scope": "turn" },
            (Wants::Permissions, false) => obj! { "permissions": Json::map(), "scope": "turn" },
        };
        self.rpc.answer(&a.request, r, o);
    }

    fn told(&mut self, method: &str, p: Json, o: &mut Out) {
        if method == "account/rateLimits/updated" {
            let l = limits(p.get("rateLimits"));
            // It says the same after every turn.
            if !l.is_empty() && !same(&l, &self.limits) { self.limits = l.clone(); o.tell(Event::Plan(l)); }
            return;
        }
        // An old talk of ours may still have something to say.
        if p.get("threadId").str().is_some_and(|t| Some(t) != self.thread.as_deref()) { return; }
        let Some(turn) = &mut self.turn else { return };
        turn.heard = Instant::now();
        let is_open = turn.ending.is_none();
        match method {
            "turn/started" => if self.turn_id.is_none() { self.turn_id = p.at("turn.id").str().map(String::from); },
            "item/agentMessage/delta" => { turn.first_word(); if is_open { o.tell(Event::Says(p.get("delta").text().into())); } }
            "thread/tokenUsage/updated" => {
                // For a turn that was broken off it says the numbers of the one before once more, so only what has been added counts.
                let u = p.at("tokenUsage.total");
                let now = ["inputTokens", "cachedInputTokens", "outputTokens"].map(|k| pieces::count(u, k));
                let [all, again, written] = [0, 1, 2].map(|i| now[i].saturating_sub(self.counted[i]));
                if all + written > 0 { turn.rounds += 1; }
                turn.read += all.saturating_sub(again);
                turn.read_again += again;
                turn.written += written;
                self.counted = now;
            }
            "item/started" | "item/completed" => {
                let i = p.get("item");
                let is_done = method == "item/completed";
                let kind = match i.get("type").text() {
                    "reasoning" => { if !is_done { o.tell(Event::Thinks); } return; }
                    // A new thing said after an earlier one is a paragraph of its own.
                    "agentMessage" => { if !is_done && std::mem::replace(&mut turn.has_said, true) && is_open { o.tell(Event::Says("\n\n".into())); } return; }
                    "commandExecution" => "run", "fileChange" => "write", "webSearch" => "web", "mcpToolCall" => "service", "imageView" => "read",
                    _ => return,
                };
                let id = i.get("id").text().to_string();
                let title = match kind { "service" => pieces::service_title(&format!("mcp__{}__{}", i.get("server").text(), i.get("tool").text()), None), "write" => i.get("changes").list().iter().filter_map(|c| c.get("path").str()).map(|p| one_line(p, 100)).collect::<Vec<_>>().join(", "), _ => pieces::title(kind, i) };
                let at = self.steps.iter().position(|s| s.0 == id);
                if !is_done { if at.is_none() { self.steps.push((id.clone(), kind.into(), title.clone())); o.tell(Event::Step { id, kind: kind.into(), title, state: StepState::Begun }); } return; }
                if let Some(at) = at { self.steps.remove(at); }
                o.tell(Event::Step { id, kind: kind.into(), title, state: if matches!(i.get("status").text(), "failed" | "declined") { StepState::Failed } else { StepState::Done } });
            }
            "error" => if !p.get("willRetry").is_true() { self.fault = Some(fault(p.get("error"))); },
            "turn/completed" => {
                if p.at("turn.id").str().is_some_and(|t| self.turn_id.as_deref().is_some_and(|ours| ours != t)) { return; }
                if p.at("turn.status").text() == "failed" { self.fault = Some(fault(p.at("turn.error"))); } else if p.at("turn.status").text() == "completed" { self.fault = None; }
                // Said while it was already ending: a turn of its own for Codex, still the same one for us.
                if self.fault.is_none() && is_open && !self.waiting.is_empty() { self.turn_id = None; return self.go_on(o); }
                self.over(o);
            }
            _ => {}
        }
    }
}

impl Tongue for Codex {
    fn begin(&mut self, o: &mut Out) {
        self.from = Instant::now();
        self.ask(Asked::Hello, "initialize", obj! { "clientInfo": obj! { "name": "windfall", "title": "Windfall", "version": env!("CARGO_PKG_VERSION") }, "capabilities": obj! { "experimentalApi": true } }, o);
    }
    fn heard(&mut self, j: Json, o: &mut Out) {
        match self.rpc.came(j) {
            Came::Asked { id, method, given } => self.asked_of_us(id, &method, given, o),
            Came::Told { method, given } => self.told(&method, given, o),
            Came::Answered { id, result } => self.answered(id, result, o),
            Came::Nothing => {}
        }
    }
    fn send(&mut self, m: Message, o: &mut Out) -> Result<(), Why> {
        if self.thread.is_none() || self.turn.as_ref().is_some_and(|t| t.ending.is_some()) { self.turn.get_or_insert_with(Turn::new); self.waiting.push_back(m); } else { self.put(m, o); }
        Ok(())
    }
    fn answer(&mut self, id: &str, parts: Vec<Part>, last: bool, o: &mut Out) -> Result<(), Why> {
        let c = self.calls.iter_mut().find(|c| c.id == id && !c.is_answered).ok_or(Why::Other)?;
        c.is_answered = true;
        let items: Vec<Json> = parts.iter().map(|p| match p { Part::Text(t) => obj! { "type": "inputText", "text": t }, Part::Picture(b) => obj! { "type": "inputImage", "imageUrl": pieces::data_url(b) } }).collect();
        self.rpc.answer(&c.request, obj! { "contentItems": Json::List(items), "success": true }, o);
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); if last { t.end(true); } }
        if last { self.lose(o); self.press(o); }
        Ok(())
    }
    fn allow(&mut self, id: &str, yes: bool, _why: &str, o: &mut Out) -> Result<(), Why> {
        let i = self.asks.iter().position(|a| a.id == id).ok_or(Why::Other)?;
        let a = self.asks.remove(i);
        self.decide(a, yes, o);
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        Ok(())
    }
    fn stop(&mut self, o: &mut Out) {
        self.waiting.clear();
        let Some(t) = &mut self.turn else { return };
        if t.ending.is_some_and(|e| !e.done) { return; }
        let was_pressed = t.ending.take().is_some_and(|e| e.pressed);
        t.end(false);
        for a in std::mem::take(&mut self.asks) { self.decide(a, false, o); }
        self.lose(o);
        if self.turn_id.is_none() && !self.asked.iter().any(|(_, a)| matches!(a, Asked::Turn)) { return self.over(o); }
        if !was_pressed { self.press(o); }
    }
    fn set(&mut self, model: Option<&str>, thought: Thought, _o: &mut Out) {
        self.is_chosen = model.is_some();
        self.model = model.map(String::from).or_else(|| (!self.has_own).then(|| QUICKEST.into()));
        self.thought = thought;
    }
    fn afresh(&mut self, o: &mut Out) {
        self.stop(o);
        // The old talk is only kept in its memory, and what it still says is passed over.
        if self.thread.take().is_none() { return; }
        self.asked.retain(|(_, a)| !matches!(a, Asked::Turn | Asked::Steer(_)));
        self.over(o);
        (self.resume, self.counted) = (None, [0; 3]);
        self.from = Instant::now();
        self.begin_talk(o);
    }
    fn until(&self) -> Option<Instant> {
        if self.thread.is_none() { return Some(self.from + WAKES); }
        let t = self.turn.as_ref()?;
        if let Some(e) = t.ending { return Some(e.since + STOPS); }
        if !self.asks.is_empty() || self.calls.iter().any(|c| !c.is_answered) { return None; }
        Some(t.heard + if self.has_own { SILENT_AT_WORK } else { SILENT })
    }
    fn late(&mut self, o: &mut Out) {
        if self.thread.is_none() { self.fail(Why::Other, "Codex did not wake up.".into(), o); } else {
            if self.turn.as_ref().is_some_and(|t| t.ending.is_none()) { self.fault = Some((Why::Busy, "Codex has not said anything for a long time.".into())); }
            self.over(o);
        }
        o.give_up = true;
    }
    fn gone(&mut self, last: &str, o: &mut Out) {
        if self.thread.is_some() && self.turn.is_none() { return; }
        let t = one_line(last.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(""), 300);
        self.waiting.clear();
        self.turn.get_or_insert_with(Turn::new);
        if self.fault.is_none() { self.fault = Some((why_from(&t), if t.is_empty() { "Codex has ended by itself.".into() } else { t })); }
        self.over(o);
    }
}

fn said(t: &str, good: bool) -> Json { obj! { "contentItems": arr![obj! { "type": "inputText", "text": t }], "success": good } }
fn fault(e: &Json) -> (Why, String) {
    let t = one_line(e.get("message").text(), 300);
    let i = e.get("codexErrorInfo");
    // Either a name, or an object with the name as its one key.
    let (name, more) = i.str().map(|s| (s, &Json::Null)).or_else(|| i.entries().first().map(|(k, v)| (k.as_str(), v))).unwrap_or(("", &Json::Null));
    let why = match name {
        "contextWindowExceeded" | "sessionBudgetExceeded" => Why::TooLong,
        n if n == "usageLimitExceeded" || n.ends_with("SpendLimitExceeded") => Why::PlanUsedUp,
        "rateLimitExceeded" | "serverOverloaded" | "flexUnavailable" | "policyCapacityUnavailable" | "internalServerError" => Why::Busy,
        "unauthorized" => Why::SignedOut,
        "cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation" | "inferenceHookDenied" => Why::Refused,
        "httpConnectionFailed" | "responseStreamConnectionFailed" | "responseStreamDisconnected" | "responseTooManyFailedAttempts" => match more.get("httpStatusCode").int() { None => Why::Offline, Some(401 | 403) => Why::SignedOut, Some(402) => Why::PlanUsedUp, _ => Why::Busy },
        _ => why_from(&t),
    };
    (why, t)
}
fn limits(r: &Json) -> Vec<Limit> {
    let is_over = !r.get("rateLimitReachedType").is_null();
    ["primary", "secondary"].iter().filter_map(|k| {
        let w = r.get(k);
        let used = w.get("usedPercent").num()? / 100.0;
        let kind = match w.get("windowDurationMins").int() { Some(300) => "five_hour".into(), Some(10080) => "week".into(), Some(40000..=45000) => "month".into(), Some(m) => format!("{m} minutes"), None => k.to_string() };
        Some(Limit { kind, used, until: w.get("resetsAt").num().map(|s| s * 1000.0), is_over: is_over && used >= 1.0 })
    }).collect()
}
fn same(a: &[Limit], b: &[Limit]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.kind == b.kind && a.used == b.used && a.is_over == b.is_over) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::*;
    fn codex(change: impl FnOnce(&mut Start)) -> Box<Codex> {
        let mut s = Start { tool: crate::Tool { name: "windfall".into(), about: "Does it.".into(), schema: Json::Null, script: "script".into() }, ..Start::default() };
        change(&mut s);
        Box::new(Codex::new(&s, PathBuf::from("x")))
    }
    fn awake<'a>(c: Box<Codex>, on: On<'a>) -> Player<'a> {
        let mut p = Player::new(c, on);
        p.hear(r#"{"id":0,"result":{}}"#);
        p.hear(r#"{"id":1,"result":{"account":{"type":"chatgpt"},"requiresOpenaiAuth":true}}"#);
        p.hear(r#"{"id":2,"result":{"thread":{"id":"T"},"model":"m","isolatedDynamicTools":true}}"#);
        p.written.clear();
        p
    }
    #[test]
    fn a_kept_talk() {
        let mut on = answers(true);
        let mut p = Player::new(codex(|_| {}), &mut on);
        p.play(include_str!("../tests/data/codex-turns.txt"), vec![say("Anna"), say("print"), say("what did you do?"), say("a poem"), Box::new(|t, o| t.stop(o)), say("clear"), Box::new(|t, o| t.afresh(o)), say("before?")]);
        let told = in_short(&p.told);
        assert_eq!(told[1..], ["whole click(\"Name\")\ntype(\"Anna Berg\")\nclick(\"City\")\ntype(\"Lund\")\nclick(\"Save\")\ndone(\"Saved Anna Berg in Lund.\")", "over by_us=false rounds=0", "whole click(\"Print\")\ndone(\"Printed.\")", "over by_us=false rounds=0",
            "says Entered Anna Berg and Lund, then saved.", "over by_us=false rounds=1", "over by_us=true rounds=0", "whole click(\"Clear\")\ndone(\"Cleared.\")", "over by_us=false rounds=0", "ready", "says nothing", "over by_us=false rounds=1"], "{told:#?}");
        assert!(p.told.iter().any(|e| matches!(e, Event::Plan(l) if l[0].kind == "month" && l[0].used == 0.33)));
    }
    #[test]
    fn nobody_is_signed_in_and_the_quick_model_is_not_there() {
        let mut on = answers(true);
        let mut p = Player::new(codex(|_| {}), &mut on);
        p.hear(r#"{"id":0,"result":{}}"#);
        p.hear(r#"{"id":2,"error":{"code":-32600,"message":"model gpt-6-luna is not supported"}}"#);
        let again = p.written.pop_back().unwrap();
        assert_eq!((again.get("method").text(), again.at("params.model").is_null()), ("thread/start", true));
        p.hear(r#"{"id":1,"result":{"account":null,"requiresOpenaiAuth":true}}"#);
        assert!(p.gave_up);
        assert_eq!(in_short(&p.told), ["failed SignedOut Nobody is signed in to Codex."]);
    }
    #[test]
    fn steered_and_stopped_before_the_turn_has_a_name() {
        let mut on = answers(false);
        let mut p = awake(codex(|_| {}), &mut on);
        p.act(&mut *say("one"));
        p.act(&mut *say("two"));
        assert_eq!(p.written.len(), 1);
        p.hear(r#"{"id":3,"result":{"turn":{"id":"t1"}}}"#);
        let steer = p.written.pop_back().unwrap();
        assert_eq!((steer.get("method").text(), steer.at("params.expectedTurnId").text()), ("turn/steer", "t1"));
        // Too late: the turn was over. It becomes one of its own, and nothing is lost.
        p.hear(r#"{"method":"turn/completed","params":{"threadId":"T","turn":{"id":"t1","status":"completed"}}}"#);
        p.written.clear();
        p.hear(r#"{"id":4,"error":{"code":-32600,"message":"no active turn to steer"}}"#);
        assert_eq!(p.written.pop_front().unwrap().at("params.input.0.text").text(), "two");
        p.act(&mut |t, o| t.stop(o));
        assert!(p.written.is_empty(), "it is told to stop when its name is known");
        p.hear(r#"{"id":5,"result":{"turn":{"id":"t2"}}}"#);
        assert_eq!(p.written.pop_front().unwrap().at("params.turnId").text(), "t2");
        p.hear(r#"{"method":"turn/completed","params":{"threadId":"T","turn":{"id":"t2","status":"interrupted"}}}"#);
        assert_eq!(in_short(&p.told), ["ready", "over by_us=false rounds=0", "over by_us=true rounds=0"]);
    }
    #[test]
    fn a_big_job_asks_first_and_says_what_it_does() {
        let mut on = |e: &Event, t: &mut dyn Tongue, o: &mut Out| if let Event::May { id, .. } = e { t.allow(id, true, "", o).unwrap(); };
        let mut p = awake(codex(|s| { s.own_tools = true; }), &mut on);
        p.act(&mut *say("make a file"));
        p.written.clear();
        p.hear(r#"{"method":"item/started","params":{"threadId":"T","turnId":"t1","item":{"type":"commandExecution","id":"c1","command":"mkdir x","status":"inProgress"}}}"#);
        p.hear(r#"{"method":"item/commandExecution/requestApproval","id":0,"params":{"threadId":"T","turnId":"t1","itemId":"c1","command":"mkdir x","cwd":"C:\\work","startedAtMs":1}}"#);
        p.hear(r#"{"method":"item/completed","params":{"threadId":"T","turnId":"t1","item":{"type":"commandExecution","id":"c1","command":"mkdir x","status":"completed"}}}"#);
        assert_eq!(p.written.pop_front().unwrap().to_string(), r#"{"id":0,"result":{"decision":"accept"}}"#);
        p.hear(r#"{"method":"item/tool/call","id":1,"params":{"threadId":"T","turnId":"t1","callId":"k","tool":"desktop_click","arguments":{}}}"#);
        assert!(p.written.pop_front().unwrap().to_string().contains(r#""success":false"#));
        p.hear(r#"{"method":"something/new","id":"x9","params":{}}"#);
        assert_eq!(p.written.pop_front().unwrap().get("id").text(), "x9");
        p.hear(r#"{"method":"turn/completed","params":{"threadId":"T","turn":{"id":"t1","status":"failed","error":{"message":"You are out of it","codexErrorInfo":"usageLimitExceeded"}}}}"#);
        assert_eq!(in_short(&p.told), ["ready", "step run mkdir x Begun", "may run mkdir x false", "step run mkdir x Done", "failed PlanUsedUp You are out of it"]);
    }
    #[test]
    fn what_went_wrong() {
        for (e, w) in [(r#"{"message":"m","codexErrorInfo":{"httpConnectionFailed":{"httpStatusCode":null}}}"#, Why::Offline), (r#"{"message":"m","codexErrorInfo":{"responseTooManyFailedAttempts":{"httpStatusCode":429}}}"#, Why::Busy), (r#"{"message":"m","codexErrorInfo":"contextWindowExceeded"}"#, Why::TooLong), (r#"{"message":"m","codexErrorInfo":"cyberPolicy"}"#, Why::Refused), (r#"{"message":"m"}"#, Why::Other)] { assert_eq!(fault(&Json::parse(e).unwrap()).0, w, "{e}"); }
    }
}
