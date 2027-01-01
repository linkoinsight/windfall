//! Claude, straight to the person's own Claude Code: one JSON object a line, both ways.
//!
//! It is started and introduced before it is needed, and our tool lives in our own process: Claude asks for it over the same line. The script
//! is read out of the call while it is written. A turn is ended at the last answer with a hook that says "do not go on", so that nobody waits
//! for a closing word.
use crate::child::{Child, How};
use crate::pieces::{self, fresh_name, level, note};
use crate::talk::{Out, Tongue, Turn, own_folder};
use crate::{Event, Limit, Message, Part, Start, StepState, Thought, Why, mcp};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::json::{Json, PartialString};
use wf_base::text::{cut, one_line};
use wf_base::{arr, obj};

/// What is asked for when nobody chose. Measured on 30 December 2026, milliseconds until the name of the tool was there, warm: Haiku 5.5 585,
/// Sonnet 5.6 787, Opus 5.6 671; Sonnet is the smallest that gets several steps on a screen right in one go.
const QUICKEST: &str = "sonnet";
/// Its own tools for a big job.
const OWN_TOOLS: &str = "Read,Write,Edit,Glob,Grep,Bash,PowerShell,WebSearch,WebFetch";

/// It has so long to wake up; to say something while it is its move; to stop when it was told to; to end by itself after the last answer.
const WAKES: Duration = Duration::from_secs(60);
const SILENT: Duration = Duration::from_secs(180);
const SILENT_AT_WORK: Duration = Duration::from_secs(75 * 60);
const STOPS: Duration = Duration::from_secs(3);
const ENDS: Duration = Duration::from_millis(800);
const BETWEEN: Duration = Duration::from_secs(10);

struct Script { id: String, reader: PartialString, /** So many bytes of it have been told. */ said: usize, /** Where the answer goes: the question's name, and the number of the call in it. */ call: Option<(String, Json)>, is_answered: bool }
struct Ask { id: String, request: String, given: Json }
enum Asked { Hello, Stop, Other }

pub(crate) struct Claude {
    server: mcp::Server, tool: String, script: String, rules: String, has_own: bool,
    model: String, session: Option<String>, thought: Thought, /** The level it was told last. */ told: Option<String>, levels: Vec<(String, String, Vec<String>)>, /** Those that can be chosen, and what they are called. */ names: Vec<(String, String)>,
    from: Instant, is_awake: bool, clearing: Option<Instant>, asked: Vec<(String, Asked)>,
    waiting: VecDeque<Message>, /** What was written to it and has not come to an end. */ sent: Vec<String>, between: Option<Instant>,
    turn: Option<Turn>, spent: f64, spent_before: f64, fault: Option<(Why, String)>,
    scripts: Vec<Script>, /** What is being written now is one of them. */ is_writing: bool, last: Option<String>, asks: Vec<Ask>, steps: Vec<(String, String, String)>,
}

/// The folder where it keeps the person's sign-in.
pub(crate) fn config_folder() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| pieces::person().join(".claude"))
}

pub(crate) fn start(s: &Start, program: &Path) -> Result<(Child, Box<dyn Tongue>), (Why, String)> {
    let config = config_folder();
    // Signed in the usual way, it needs nothing out of the person's settings. Who signs in through them (a key, a company's gateway) has
    // to have them read; then what else is in them comes along.
    let is_plain = config.join(".credentials.json").exists();
    let theirs = s.own_tools.then(|| wf_base::files::read_json(&config.join("settings.json")).ok().flatten()).flatten().unwrap_or_default();
    let mut args: Vec<String> = ["-p", "--input-format=stream-json", "--output-format=stream-json", "--verbose", "--include-partial-messages", "--permission-prompt-tool=stdio", "--permission-mode=default"].map(String::from).into();
    args.push(format!("--setting-sources={}", if is_plain { "" } else { "user" }));
    let model = s.model.clone().unwrap_or_else(|| QUICKEST.into());
    args.push(format!("--model={model}"));
    let told = if s.own_tools && s.thought == Thought::Auto { None } else { level(s.thought, &["low", "medium", "high"]) };
    if let Some(l) = &told { args.push(format!("--effort={l}")); }
    args.push(format!("--tools={}", if s.own_tools { OWN_TOOLS } else if s.services { "ToolSearch" } else { "" }));
    args.push(format!("--allowedTools=mcp__{}{}", mcp::SERVER, if s.services { ",ToolSearch" } else { "" }));
    if !s.services { args.push("--strict-mcp-config".into()); }
    // Unless it is told so, it asks about no command that it takes for harmless and nothing it reads in its own folder. We judge that ourselves, in no time.
    if s.own_tools { args.push(format!("--settings={}", obj! { "permissions": obj! { "ask": arr!["Bash", "PowerShell", "Read", "Grep", "WebFetch"] } })); }
    // What the person never lets it do holds here too.
    let mut never: Vec<&str> = theirs.at("permissions.deny").list().iter().filter_map(Json::str).filter(|r| !r.contains('\0')).collect();
    // The Windfall the person has linked to it themselves would be a second pair of hands.
    if s.kin.has_us { never.push("mcp__windfall"); }
    if !never.is_empty() { args.push(format!("--disallowedTools={}", never.join(","))); }
    let session = match &s.session {
        Some(id) => { args.push(format!("--resume={id}")); Some(id.clone()) }
        None if s.own_tools => { let id = fresh_name(); args.push(format!("--session-id={id}")); Some(id) }
        None => { args.push("--no-session-persistence".into()); None }
    };
    let env: Vec<(String, Option<String>)> = [
        // A script may take as long as it takes, and waits for the person where it must.
        ("CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS", "0"), ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1"),
        // A broken-off answer asked for a second time would do the same steps twice.
        ("CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK", "1"),
        ("CLAUDE_CODE_MAX_RETRIES", if s.own_tools { "10" } else { "3" }),
        // No title is thought out for a talk nobody lists, and nothing of ours goes into the person's own memory of their work.
        ("CLAUDE_CODE_DISABLE_TERMINAL_TITLE", "1"), ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"), ("CLAUDE_CODE_SKIP_PROMPT_HISTORY", if session.is_some() { "0" } else { "1" }),
        ("CLAUDE_CODE_STARTUP_FAILURE_RESULTS", "1"), ("CLAUDE_CODE_ENTRYPOINT", "windfall"), (mcp::IN_HAND, "1"),
    ].map(|(k, v)| (k.to_string(), Some(v.to_string()))).into();
    let without = move |name: &str| {
        // What a Claude that happens to have started us left behind. The person's own way of signing in stays where it is the only one.
        let its = name == "CLAUDECODE" || name.starts_with("CLAUDE_") || name.starts_with("CLAUDE_AGENT") || name == "AI_AGENT";
        let ways_in = name.starts_with("ANTHROPIC_") || name.starts_with("CLAUDE_CODE_USE_") || name == "CLAUDE_CODE_OAUTH_TOKEN" || name.starts_with("CLAUDE_CODE_SKIP_");
        if name == "CLAUDE_CONFIG_DIR" { false } else if ways_in { is_plain } else { its || pieces::is_of_an_editor(name) || name.starts_with("MCP_") }
    };
    let folder = own_folder(&s.folder)?;
    let (program, args) = crate::kinds::real(program, &args).map_err(|e| (Why::NotThere, e))?;
    let child = Child::start(&How { program: &program, args: &args, folder: &folder, env: &env, without: &without, shown: None }).map_err(|e| (Why::NotThere, format!("Claude did not start: {}", e.message())))?;
    let mut rules = s.rules.clone();
    // What the person has written for Claude to keep to counts where Claude works as itself.
    if s.own_tools && let Ok(t) = wf_base::files::read_text(&config.join("CLAUDE.md")) && !t.trim().is_empty() { rules.push_str(&format!("\n\nWhat the person asks of you in all work:\n{}", cut(t.trim(), 24_000))); }
    Ok((child, Box::new(Claude::new(s, rules, model, told, session))))
}

impl Claude {
    pub fn new(s: &Start, rules: String, model: String, told: Option<String>, session: Option<String>) -> Claude {
        let server = mcp::of_tool(&s.tool);
        Claude {
            tool: format!("mcp__{}__{}", server.name, s.tool.name), server, script: s.tool.script.clone(), rules, has_own: s.own_tools, model, session, thought: s.thought, told, levels: Vec::new(), names: Vec::new(),
            from: Instant::now(), is_awake: false, clearing: None, asked: Vec::new(), waiting: VecDeque::new(), sent: Vec::new(), between: None,
            turn: None, spent: 0.0, spent_before: 0.0, fault: None, scripts: Vec::new(), is_writing: false, last: None, asks: Vec::new(), steps: Vec::new(),
        }
    }

    fn ask(&mut self, what: Asked, request: Json, o: &mut Out) {
        let id = format!("wf_{}", fresh_name());
        o.write(obj! { "type": "control_request", "request_id": &id, "request": request });
        self.asked.push((id, what));
    }
    fn reply(&self, request: &str, response: Json, o: &mut Out) { o.write(obj! { "type": "control_response", "response": obj! { "subtype": "success", "request_id": request, "response": response } }); }
    fn reply_call(&self, request: &str, id: &Json, r: &mcp::Result, o: &mut Out) { self.reply(request, obj! { "mcp_response": mcp::answer(id, r) }, o); }

    /// Writes it down for Claude. In the middle of a turn it joins in: at once when only words are being written, else after the script.
    fn put(&mut self, m: Message, o: &mut Out) {
        let is_in_between = !self.sent.is_empty();
        if let Some(l) = self.wanted_level(m.thought.unwrap_or(self.thought)) && self.told.as_deref() != Some(&l) {
            self.ask(Asked::Other, obj! { "subtype": "apply_flag_settings", "settings": obj! { "effortLevel": &l } }, o);
            self.told = Some(l);
        }
        let content = if m.pictures.is_empty() { Json::from(m.text) } else {
            let mut all: Vec<Json> = m.pictures.iter().map(|p| obj! { "type": "image", "source": obj! { "type": "base64", "media_type": pieces::kind_of(p), "data": pieces::base64(p) } }).collect();
            if !m.text.is_empty() { all.push(obj! { "type": "text", "text": m.text }); }
            Json::List(all)
        };
        let name = fresh_name();
        // "Composed by the program": what the person said is never read as a command of Claude Code or as the name of a file.
        let mut j = obj! { "type": "user", "message": obj! { "role": "user", "content": content }, "parent_tool_use_id": Json::Null, "session_id": "", "uuid": &name, "client_composed": true };
        if is_in_between { j.set("priority", if self.scripts.is_empty() && self.steps.is_empty() && self.asks.is_empty() { "now" } else { "next" }); }
        o.write(j);
        self.sent.push(name);
        self.between = None;
        self.turn.get_or_insert_with(Turn::new).heard = Instant::now();
    }
    /// None where the level is Claude's own business.
    fn wanted_level(&self, t: Thought) -> Option<String> {
        if self.has_own && t == Thought::Auto && self.told.is_none() { return None; }
        let has = self.levels.iter().find(|(name, full, _)| *name == self.model || *full == self.model);
        match has { Some((_, _, l)) if l.is_empty() => None, Some((_, _, l)) => level(t, &l.iter().map(String::as_str).collect::<Vec<_>>()), None => level(t, &["low", "medium", "high"]) }
    }

    fn hello(&mut self, r: &Json, o: &mut Out) {
        // "default" is what is chosen when nothing is, and that is ours to choose.
        self.names = r.get("models").list().iter().filter(|m| m.get("value").text() != "default" && !m.get("value").text().is_empty()).map(|m| (m.get("value").text().to_string(), m.get("displayName").str().unwrap_or(m.get("value").text()).to_string())).collect();
        self.levels = r.get("models").list().iter().map(|m| (m.get("value").text().into(), m.get("resolvedModel").text().into(), m.get("supportedEffortLevels").list().iter().map(|l| l.text().to_string()).collect())).collect();
        self.is_awake = true;
        self.ready(o);
    }
    fn ready(&mut self, o: &mut Out) {
        let model = self.levels.iter().find(|(name, full, _)| (*name == self.model || *full == self.model) && !full.is_empty()).map_or(self.model.clone(), |(_, full, _)| full.clone());
        o.tell(Event::Ready { session: self.session.clone(), model: Some(model), models: self.names.clone() });
        self.go_on(o);
    }
    /// What was said while it could not listen.
    fn go_on(&mut self, o: &mut Out) {
        if !self.is_awake || self.clearing.is_some() || self.turn.as_ref().is_some_and(|t| t.ending.is_some()) { return; }
        while let Some(m) = self.waiting.pop_front() { self.put(m, o); }
    }

    fn streamed(&mut self, e: &Json, o: &mut Out) {
        let Some(turn) = &mut self.turn else { return };
        match e.get("type").text() {
            "message_start" => {
                turn.rounds += 1;
                let u = e.at("message.usage");
                turn.read += pieces::count(u, "input_tokens") + pieces::count(u, "cache_creation_input_tokens");
                turn.read_again += pieces::count(u, "cache_read_input_tokens");
                if turn.ending.is_some_and(|x| x.done && !x.pressed) { self.press(o); }
                // It begins anew, although a script was not yet through: that one will never come to its end, and lines of it may be done.
                else if self.scripts.iter().any(|s| s.call.is_none() && !s.is_answered) { self.broken(o); }
            }
            "content_block_start" => {
                let b = e.get("content_block");
                self.is_writing = b.get("type").text() == "tool_use" && b.get("name").text() == self.tool;
                match b.get("type").text() {
                    "thinking" | "redacted_thinking" => o.tell(Event::Thinks),
                    "tool_use" => {
                        turn.first_word();
                        if self.is_writing { self.scripts.push(Script { id: b.get("id").text().into(), reader: PartialString::new(&self.script), said: 0, call: None, is_answered: false }); }
                    }
                    _ => {}
                }
            }
            "content_block_delta" => {
                let d = e.get("delta");
                match d.get("type").text() {
                    "text_delta" => { turn.first_word(); turn.has_said = true; if turn.ending.is_none() { o.tell(Event::Says(d.get("text").text().into())); } }
                    "input_json_delta" if self.is_writing => if let Some(s) = self.scripts.last_mut().filter(|s| s.call.is_none() && !s.is_answered) {
                        let piece = s.reader.push(d.get("partial_json").text());
                        s.said += piece.len();
                        if !piece.is_empty() { o.tell(Event::Script { id: s.id.clone(), piece: piece.into() }); }
                    },
                    _ => {}
                }
            }
            "content_block_stop" => self.is_writing = false,
            "message_delta" => {
                turn.written += pieces::count(e.get("usage"), "output_tokens");
                match e.at("delta.stop_reason").text() {
                    "refusal" => self.fault = Some((Why::Refused, "Claude does not want to do this.".into())),
                    // Claude Code asks it to write on, or anew. The lines that are done would be done twice.
                    "max_tokens" if self.scripts.iter().any(|s| s.call.is_none() && !s.is_answered) => self.broken(o),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn press(&mut self, o: &mut Out) {
        if let Some(e) = self.turn.as_mut().and_then(|t| t.ending.as_mut()) { e.pressed = true; }
        self.ask(Asked::Stop, obj! { "subtype": "interrupt", "cancel_queued": true }, o);
    }
    /// It gave up a script in the middle and would write another. That is not for it to decide alone: it does not know what is done.
    fn broken(&mut self, o: &mut Out) {
        self.fault = Some((Why::Other, "It broke off in the middle of a script.".into()));
        self.lose(o);
        if let Some(t) = &mut self.turn { t.end(true); }
        self.press(o);
    }
    /// All scripts that will come to nothing. Whoever was told of one hears that it is over.
    fn lose(&mut self, o: &mut Out) {
        for s in std::mem::take(&mut self.scripts) {
            if s.is_answered { continue; }
            if s.said > 0 || s.call.is_some() { o.tell(Event::ScriptLost { id: s.id }); }
            if let Some((request, id)) = &s.call { self.reply_call(request, id, &mcp::Result::error("It was stopped."), o); }
        }
    }

    fn called(&mut self, request: &str, c: mcp::Call, o: &mut Out) {
        let id = c.meta.get("claudecode/toolUseId").str().unwrap_or(request).to_string();
        let have = self.scripts.iter().position(|s| s.id == id);
        if self.turn.as_ref().is_none_or(|t| t.ending.is_some()) {
            if let Some(i) = have { let s = self.scripts.remove(i); if s.said > 0 { o.tell(Event::ScriptLost { id: s.id }); } }
            return self.reply_call(request, &c.id, &mcp::Result::error("Not done: the job was already over."), o);
        }
        let Some(whole) = c.given.get(&self.script).str() else {
            if let Some(i) = have { let s = self.scripts.remove(i); if s.said > 0 { o.tell(Event::ScriptLost { id: s.id }); } }
            return self.reply_call(request, &c.id, &mcp::Result::error(format!("Nothing was done: it takes one text, \"{}\", and that was not there.", self.script)), o);
        };
        let i = have.unwrap_or_else(|| { self.scripts.push(Script { id: id.clone(), reader: PartialString::new(&self.script), said: 0, call: None, is_answered: false }); self.scripts.len() - 1 });
        let Some(s) = self.scripts.get_mut(i) else { return };
        // What has not been told yet, so that whoever goes by the pieces has all of it.
        if s.said < whole.len() && let Some(rest) = whole.strip_prefix(s.reader.so_far()) { o.tell(Event::Script { id: id.clone(), piece: rest.into() }); }
        s.said = whole.len().max(1);
        s.call = Some((request.into(), c.id));
        o.tell(Event::ScriptEnd { id, whole: whole.into() });
    }

    fn asked_of_us(&mut self, j: &Json, o: &mut Out) {
        let (request, q) = (j.get("request_id").text(), j.get("request"));
        match q.get("subtype").text() {
            "mcp_message" => match self.server.hear(q.get("message")) {
                mcp::Heard::Call(c) => self.called(request, c, o),
                mcp::Heard::Answer(a) => self.reply(request, obj! { "mcp_response": a }, o),
                mcp::Heard::TakenBack(_) | mcp::Heard::Nothing => self.reply(request, obj! { "mcp_response": obj! { "jsonrpc": "2.0", "result": Json::map(), "id": 0 } }, o),
            },
            "hook_callback" => {
                let over = self.last.is_some() && self.last.as_deref() == q.get("tool_use_id").str().or(q.at("input.tool_use_id").str());
                self.reply(request, if over { obj! { "continue": false, "stopReason": "Done." } } else { obj! { "continue": true } }, o);
            }
            "can_use_tool" => {
                let name = q.get("tool_name").text();
                if name == self.tool || name == "ToolSearch" { return self.reply(request, obj! { "behavior": "allow", "updatedInput": q.get("input").clone() }, o); }
                if self.turn.as_ref().is_none_or(|t| t.ending.is_some()) { return self.reply(request, obj! { "behavior": "deny", "message": "It was stopped." }, o); }
                let id = q.get("tool_use_id").str().unwrap_or(request).to_string();
                let kind = kind_of(name);
                let title = [q.get("title").text(), q.get("description").text(), q.get("display_name").text(), name].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
                let why = q.get("decision_reason_type").text();
                o.tell(Event::May { id: id.clone(), kind: kind.into(), title: if name.starts_with("mcp__") { pieces::service_title(name, Some(q.get("display_name").text())) } else { one_line(title, 200) }, shown: pieces::shown(q.get("input")), doubted: q.get("requires_user_interaction").is_true() || ["safety", "classifier", "dangerous"].iter().any(|w| why.to_lowercase().contains(w)) });
                self.asks.push(Ask { id, request: request.into(), given: q.get("input").clone() });
            }
            "elicitation" => self.reply(request, obj! { "action": "decline" }, o),
            other => {
                note(format!("Claude asked for something unknown: {}", wf_base::text::plain_name(other)));
                o.write(obj! { "type": "control_response", "response": obj! { "subtype": "error", "request_id": request, "error": "Windfall does not do this." } });
            }
        }
    }

    fn answered(&mut self, r: &Json, o: &mut Out) {
        let Some(i) = self.asked.iter().position(|(id, _)| id == r.get("request_id").text()) else { return };
        let (_, what) = self.asked.remove(i);
        let is_good = r.get("subtype").text() == "success";
        match what {
            Asked::Hello if is_good => self.hello(r.get("response"), o),
            Asked::Hello => { let t = one_line(r.get("error").text(), 300); o.tell(Event::Failed(pieces::why_from(&t), t)); o.give_up = true; }
            Asked::Stop => {
                let gone = r.at("response.cancelled");
                self.sent.retain(|s| !gone.list().iter().any(|g| g.str() == Some(s)));
                // It was stopped before Claude had begun with it: there comes nothing more.
                if self.sent.is_empty() && !gone.list().is_empty() { self.over(o); }
            }
            Asked::Other => if !is_good { note(format!("Claude would not: {}", one_line(r.get("error").text(), 120))); },
        }
    }

    fn result(&mut self, j: &Json, o: &mut Out) {
        let total = j.get("total_cost_usd").num().unwrap_or(self.spent);
        self.spent_before = self.spent_before.min(total);
        self.spent = total;
        if let Some(why) = j.get("startup_failure_reason").str() {
            let t = one_line(j.get("errors").list().iter().filter_map(Json::str).next().or(j.get("result").str()).unwrap_or(why), 300);
            o.tell(Event::Failed(pieces::why_from(&t), t));
            (self.turn, o.give_up) = (None, true);
            return;
        }
        if j.has("local_command") || self.turn.is_none() { return; }
        let of = j.get("user_message_uuids");
        if of.is_null() { self.sent.clear(); } else { self.sent.retain(|s| !of.list().iter().any(|u| u.str() == Some(s))); }
        self.lose(o);
        if j.get("is_error").is_true() && self.fault.is_none() && self.turn.as_ref().is_some_and(|t| t.ending.is_none()) {
            let t = one_line(j.get("result").str().or(j.at("errors.0").str()).unwrap_or(""), 300);
            let why = match j.get("terminal_reason").text() { "prompt_too_long" => Why::TooLong, _ => match j.get("api_error_status").int() { Some(401 | 403) => Why::SignedOut, Some(402) => Why::PlanUsedUp, Some(429) if pieces::why_from(&t) == Why::Other => Why::Busy, Some(500..=599) => Why::Busy, _ => pieces::why_from(&t) } };
            self.fault = Some((why, t));
        }
        // What was said in the middle and not yet looked at is a turn of its own for Claude, and still the same one for us.
        if !self.sent.is_empty() && self.turn.as_ref().is_some_and(|t| t.ending.is_none_or(|e| e.done)) {
            (self.fault, self.last, self.between) = (None, None, Some(Instant::now()));
            if let Some(t) = &mut self.turn { t.ending = None; }
            return self.go_on(o);
        }
        self.over(o);
    }

    /// The turn is over, however it went. Each ends with one `Over` or one `Failed`.
    fn over(&mut self, o: &mut Out) {
        self.lose(o);
        for (id, kind, title) in std::mem::take(&mut self.steps) { o.tell(Event::Step { id, kind, title, state: StepState::Failed }); }
        self.asks.clear();
        (self.last, self.between) = (None, None);
        self.sent.clear();
        let Some(turn) = self.turn.take() else { return };
        let by_us = turn.ending.is_some_and(|e| !e.done);
        let mut cost = turn.cost();
        cost.dollars = Some((self.spent - self.spent_before).max(0.0));
        self.spent_before = self.spent;
        match self.fault.take() { Some((why, t)) if !by_us => o.tell(Event::Failed(why, t)), _ => o.tell(Event::Over { cost, by_us }) }
        self.go_on(o);
    }
}

impl Tongue for Claude {
    fn begin(&mut self, o: &mut Out) {
        let mut q = obj! { "subtype": "initialize",
            "hooks": obj! { "PostToolUse": arr![obj! { "matcher": &self.tool, "hookCallbackIds": arr!["last"] }] },
            "sdkMcpServers": arr![&self.server.name],
            // Said beforehand, so that nobody has to ask for it: three rounds less.
            "sdkMcpServerManifests": Json::map().with(&self.server.name, obj! { "initializeResult": self.server.hello(None), "toolsListResult": self.server.list() }) };
        if self.has_own { q.set("appendSystemPrompt", &self.rules); } else { q.set("systemPrompt", arr![&self.rules]); }
        self.from = Instant::now();
        self.ask(Asked::Hello, q, o);
    }

    fn heard(&mut self, j: Json, o: &mut Out) {
        let kind = j.get("type").text();
        if kind != "keep_alive" && let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        if matches!(kind, "stream_event" | "assistant") || kind == "system" && j.get("subtype").text() == "status" { self.between = None; }
        // What a helper of its own says is not said to the person.
        let is_its_own = j.get("parent_tool_use_id").is_null();
        match kind {
            "stream_event" if is_its_own => self.streamed(j.get("event"), o),
            "control_request" => self.asked_of_us(&j, o),
            "control_response" => self.answered(j.get("response"), o),
            "control_cancel_request" => {
                let id = j.get("request_id").text();
                self.asks.retain(|a| a.request != id);
                if let Some(i) = self.scripts.iter().position(|s| s.call.as_ref().is_some_and(|c| c.0 == id)) { let s = self.scripts.remove(i); if !s.is_answered { o.tell(Event::ScriptLost { id: s.id }); } }
            }
            "result" => self.result(&j, o),
            "assistant" if is_its_own => {
                if let Some(e) = j.get("error").str() {
                    let said = j.at("message.content").list().iter().find_map(|c| c.get("text").str()).unwrap_or(e);
                    self.fault = Some((why_of(e, said), one_line(said, 300)));
                }
                for b in j.at("message.content").list().iter().filter(|b| matches!(b.get("type").text(), "tool_use" | "server_tool_use") && b.get("name").text() != self.tool && b.get("name").text() != "ToolSearch") {
                    let (id, name) = (b.get("id").text().to_string(), b.get("name").text());
                    if self.steps.iter().any(|s| s.0 == id) { continue; }
                    let step = (id, kind_of(name).to_string(), pieces::title(name, b.get("input")));
                    o.tell(Event::Step { id: step.0.clone(), kind: step.1.clone(), title: step.2.clone(), state: StepState::Begun });
                    self.steps.push(step);
                }
            }
            "user" => for r in j.at("message.content").list().iter().filter(|r| r.get("type").text() == "tool_result") {
                let id = r.get("tool_use_id").text();
                if let Some(i) = self.steps.iter().position(|s| s.0 == id) { let (id, kind, title) = self.steps.remove(i); o.tell(Event::Step { id, kind, title, state: if r.get("is_error").is_true() { StepState::Failed } else { StepState::Done } }); }
                // Told of, never asked for, and yet answered: Claude Code itself turned it down, and Claude would write it once more.
                if self.scripts.iter().any(|s| s.id == id && s.said > 0 && s.call.is_none() && !s.is_answered) { return self.broken(o); }
                self.scripts.retain(|s| s.id != id);
            },
            "system" if j.get("subtype").text() == "init" => {
                if let Some(id) = j.get("session_id").str() && self.session.is_some() { self.session = Some(id.into()); }
                let has = j.get("mcp_servers").list().iter().any(|s| s.get("name").text() == self.server.name && matches!(s.get("status").text(), "failed" | "disabled"));
                if has { note("Claude would not take our tool"); self.fault = Some((Why::Other, "Claude would not take Windfall as its tool.".into())); }
            }
            "conversation_reset" => if self.clearing.take().is_some() {
                if self.session.is_some() && let Some(id) = j.get("new_conversation_id").str() { self.session = Some(id.into()); }
                self.ready(o);
            },
            "rate_limit_event" => { let l = limits(j.get("rate_limit_info")); if !l.is_empty() { o.tell(Event::Plan(l)); } }
            _ => {}
        }
    }

    fn send(&mut self, m: Message, o: &mut Out) -> Result<(), Why> {
        if !self.is_awake || self.clearing.is_some() || self.turn.as_ref().is_some_and(|t| t.ending.is_some()) {
            if self.turn.is_none() { self.turn = Some(Turn::new()); }
            self.waiting.push_back(m);
        } else { self.put(m, o); }
        Ok(())
    }

    fn answer(&mut self, id: &str, parts: Vec<Part>, last: bool, o: &mut Out) -> Result<(), Why> {
        let s = self.scripts.iter_mut().find(|s| s.id == id && !s.is_answered).ok_or(Why::Other)?;
        let (request, n) = s.call.take().ok_or(Why::Busy)?;
        s.is_answered = true;
        self.reply_call(&request, &n, &mcp::Result { parts, failed: false }, o);
        if let Some(t) = &mut self.turn {
            t.heard = Instant::now();
            if last { t.end(true); self.last = Some(id.into()); }
        }
        Ok(())
    }

    fn allow(&mut self, id: &str, yes: bool, why: &str, o: &mut Out) -> Result<(), Why> {
        let i = self.asks.iter().position(|a| a.id == id).ok_or(Why::Other)?;
        let a = self.asks.remove(i);
        self.reply(&a.request, if yes { obj! { "behavior": "allow", "updatedInput": a.given } } else { obj! { "behavior": "deny", "message": if why.is_empty() { "The person said no. Do not try it in another way." } else { why } } }, o);
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        Ok(())
    }

    fn stop(&mut self, o: &mut Out) {
        self.waiting.clear();
        let Some(t) = &mut self.turn else { return };
        if t.ending.is_some_and(|e| !e.done) { return; }
        let was_ending = t.ending.take().is_some_and(|e| e.pressed);
        t.end(false);
        // It has not been given anything yet, so there is nothing for it to stop.
        if self.sent.is_empty() { return self.over(o); }
        self.lose(o);
        for a in std::mem::take(&mut self.asks) { self.reply(&a.request, obj! { "behavior": "deny", "message": "It was stopped.", "interrupt": true }, o); }
        if !was_ending { self.press(o); }
    }

    fn set(&mut self, model: Option<&str>, thought: Thought, o: &mut Out) {
        let model = model.unwrap_or(QUICKEST);
        if model != self.model { self.model = model.into(); self.told = None; self.ask(Asked::Other, obj! { "subtype": "set_model", "model": model }, o); }
        self.thought = thought;
    }

    fn afresh(&mut self, o: &mut Out) {
        self.stop(o);
        if !self.is_awake || self.clearing.is_some() { return; }
        self.clearing = Some(Instant::now());
        // The one message that is meant as a command. Whatever is still being stopped ends first: Claude takes one after the other.
        o.write(obj! { "type": "user", "message": obj! { "role": "user", "content": "/clear" }, "parent_tool_use_id": Json::Null, "session_id": "", "uuid": fresh_name() });
    }

    fn until(&self) -> Option<Instant> {
        if !self.is_awake { return Some(self.from + WAKES); }
        if let Some(c) = self.clearing { return Some(c + BETWEEN); }
        let t = self.turn.as_ref()?;
        if let Some(e) = t.ending { return Some(e.since + if e.done && !e.pressed { ENDS } else { STOPS }); }
        if let Some(b) = self.between { return Some(b + BETWEEN); }
        if !self.asks.is_empty() || self.scripts.iter().any(|s| s.call.is_some()) { return None; }
        Some(t.heard + if self.has_own { SILENT_AT_WORK } else { SILENT })
    }

    fn late(&mut self, o: &mut Out) {
        if self.is_awake && self.clearing.is_none() && let Some(t) = &self.turn {
            match t.ending {
                // The hook did not end it: some companies switch hooks off.
                Some(e) if e.done && !e.pressed => return self.press(o),
                Some(_) => self.over(o),
                None if self.between.is_some() => return self.over(o),
                None => { self.fault = Some((Why::Busy, "Claude has not said anything for a long time.".into())); self.over(o); }
            }
        } else { o.tell(Event::Failed(Why::Other, if self.is_awake { "Claude did not begin afresh." } else { "Claude did not wake up." }.into())); self.turn = None; }
        // Nobody knows what it is doing. It is ended, and the next message gets a new one.
        o.give_up = true;
    }

    fn gone(&mut self, last: &str, o: &mut Out) {
        let t = one_line(last.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(""), 300);
        if !self.is_awake || self.turn.is_some() {
            if self.fault.is_none() { self.fault = Some((pieces::why_from(&t), if t.is_empty() { "Claude has ended by itself.".into() } else { t })); }
            if self.turn.is_none() { self.turn = Some(Turn::new()); }
            self.waiting.clear();
            if self.turn.as_ref().is_some_and(|t| t.ending.is_some()) { self.fault = None; }
            self.over(o);
        }
    }
}

/// "read", "write", "run", "web", "service", "other": the same words for all assistants.
fn kind_of(tool: &str) -> &'static str {
    match tool { "Read" | "Glob" | "Grep" | "LS" => "read", "Write" | "Edit" | "NotebookEdit" => "write", "Bash" | "PowerShell" => "run", "WebSearch" | "WebFetch" | "web_search" | "web_fetch" => "web", t if t.starts_with("mcp__") => "service", _ => "other" }
}
/// Claude Code's own names for what went wrong.
fn why_of(name: &str, said: &str) -> Why {
    match name {
        "authentication_failed" | "oauth_org_not_allowed" | "verification_required" | "cloud_credential_error" => Why::SignedOut,
        "billing_error" | "account_on_hold" => Why::PlanUsedUp,
        // The same name for "too many at once" and for "your week is used up"; only the second says when it begins again.
        "rate_limit" => if pieces::why_from(said) == Why::Busy { Why::Busy } else { Why::PlanUsedUp },
        "overloaded" | "server_error" => if pieces::why_from(said) == Why::Offline { Why::Offline } else { Why::Busy },
        "invalid_request" => match pieces::why_from(said) { Why::TooLong => Why::TooLong, Why::Refused => Why::Refused, _ => Why::Other },
        _ => pieces::why_from(said),
    }
}
fn limits(i: &Json) -> Vec<Limit> {
    let when = |j: &Json| j.get("resetsAt").num().map(|s| s * 1000.0);
    let mut all: Vec<Limit> = i.get("unifiedWindows").entries().iter().filter_map(|(k, w)| Some(Limit { kind: plain(k), used: w.get("utilization").num()?, until: when(w), is_over: w.get("status").text() == "rejected" })).collect();
    if all.is_empty() && let Some(k) = i.get("rateLimitType").str() {
        let is_over = i.get("status").text() == "rejected";
        if let Some(used) = i.get("utilization").num().or(is_over.then_some(1.0)) { all.push(Limit { kind: plain(k), used, until: when(i), is_over }); }
    }
    all
}
fn plain(kind: &str) -> String { match kind { "seven_day" => "week".into(), k => k.into() } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::*;
    fn claude() -> Box<Claude> {
        let s = Start { tool: crate::Tool { name: "windfall".into(), about: "Does it.".into(), schema: Json::Null, script: "script".into() }, ..Start::default() };
        Box::new(Claude::new(&s, "Rules".into(), "sonnet".into(), Some("low".into()), None))
    }
    /// The lines of the stream that begin a turn, and a script of which so much has come.
    const HELLO: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"ID","response":{"models":[{"value":"default","displayName":"Default"},{"value":"sonnet","displayName":"Sonnet","resolvedModel":"claude-sonnet-5-6","supportedEffortLevels":["low","medium","high"]}]}}}"#;
    fn awake<'a>(on: On<'a>) -> Player<'a> {
        let mut p = Player::new(claude(), on);
        let hello = p.written.pop_front().unwrap();
        p.hear(&HELLO.replace("ID", hello.get("request_id").text()));
        p
    }
    fn stream(e: &str) -> String { format!(r#"{{"type":"stream_event","parent_tool_use_id":null,"event":{e}}}"#) }
    fn begin_script(p: &mut Player, id: &str, piece: &str) {
        p.hear(&stream(&format!(r#"{{"type":"content_block_start","content_block":{{"type":"tool_use","id":"{id}","name":"mcp__{}__windfall"}}}}"#, mcp::SERVER)));
        p.hear(&stream(&obj! { "type": "content_block_delta", "delta": obj! { "type": "input_json_delta", "partial_json": piece } }.to_string()));
    }
    fn call(id: &str, script: &str) -> String { obj! { "type": "control_request", "request_id": format!("q{id}"), "request": obj! { "subtype": "mcp_message", "message": obj! { "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": obj! { "name": "windfall", "arguments": obj! { "script": script }, "_meta": obj! { "claudecode/toolUseId": id } } } } }.to_string() }
    const START: &str = r#"{"type":"message_start","message":{"usage":{"input_tokens":2}}}"#;

    #[test]
    fn a_kept_talk_with_stops_and_steering() {
        let mut on = answers(true);
        let mut p = Player::new(claude(), &mut on);
        p.play(include_str!("../tests/data/claude-turns.txt"), vec![say("next song"), say("write to Anna"), say("a long poem"), Box::new(|t, o| t.stop(o)), say("clear it"), say("a poem"), say("no, the forest"), say("louder"),
            Box::new(|t, o| t.afresh(o)), say("what before?"), say("be quiet")]);
        let told = in_short(&p.told);
        assert_eq!(told[..5], ["ready", "script click(\"Next\")", "whole click(\"Next\")", "over by_us=false rounds=1", "thinks"], "{told:#?}");
        assert_eq!(told.iter().filter(|t| *t == "over by_us=false rounds=1").count(), 6, "{told:#?}");
        // The poem that was stopped: what had come of it was told, then that it is lost, then that it is over.
        let lost = told.iter().position(|t| t == "lost").unwrap();
        assert!(told[lost - 1].starts_with("script click(\"Text\")") && told[lost + 1] == "over by_us=true rounds=1", "{told:#?}");
        // Steered: two scripts, one turn.
        assert_eq!(told.iter().filter(|t| *t == "over by_us=false rounds=2").count(), 1, "{told:#?}");
        assert!(told.contains(&"says nothing".into()) && told.iter().filter(|t| *t == "ready").count() == 2);
        // The pieces of each script are the script.
        let (mut pieces, mut wholes) = (String::new(), 0);
        for e in &p.told { match e { Event::Script { piece, .. } => pieces.push_str(piece), Event::ScriptLost { .. } => pieces.clear(), Event::ScriptEnd { whole, .. } => { assert_eq!(*whole, std::mem::take(&mut pieces)); wholes += 1; } _ => {} } }
        assert_eq!(wholes, 7);
        let Some(Event::Plan(l)) = p.told.iter().find(|e| matches!(e, Event::Plan(_))) else { panic!() };
        assert_eq!((l[0].kind.as_str(), l[0].used, l[0].until, l[0].is_over), ("week", 0.54, Some(1798786800000.0), false));
    }
    #[test]
    fn a_service_of_the_person_asks_first() {
        let mut on = |e: &Event, t: &mut dyn Tongue, o: &mut Out| match e { Event::ScriptEnd { id, .. } => t.answer(id, vec![], true, o).unwrap(), Event::May { id, .. } => { t.allow(id, false, "Not now.", o).unwrap(); assert_eq!(t.allow(id, true, "", o), Err(Why::Other)); } _ => {} };
        let mut p = Player::new(claude(), &mut on);
        p.play(include_str!("../tests/data/claude-services.txt"), vec![say("quiet"), say("my calendar?")]);
        let told = in_short(&p.told);
        let at = told.iter().position(|t| t.starts_with("step")).unwrap();
        assert_eq!(told[at..at + 3], ["step service Google Calendar: list events Begun", "may service Google Calendar: List Events false", "step service Google Calendar: list events Failed"], "{told:#?}");
    }
    #[test]
    fn nobody_is_signed_in() {
        let mut on = answers(true);
        let mut p = Player::new(claude(), &mut on);
        p.play(include_str!("../tests/data/claude-signedout.txt"), vec![say("hello"), say("hello again")]);
        assert_eq!(in_short(&p.told), ["ready", "failed SignedOut Not logged in · Please run /login", "failed SignedOut Not logged in · Please run /login"]);
    }
    #[test]
    fn a_script_that_is_begun_anew_is_never_done_twice() {
        for how in [stream(START), stream(r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{}}"#), r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"InputValidationError"}]}}"#.to_string()] {
            let mut on = answers(false);
            let mut p = awake(&mut on);
            p.act(&mut *say("do it"));
            p.written.clear();
            p.hear(&stream(START));
            begin_script(&mut p, "t1", r#"{"script":"click(1)\ncli"#);
            p.hear(&how);
            // Claude is stopped at once, and the next message waits until it has stopped.
            assert_eq!(p.written.pop_front().unwrap().at("request.subtype").text(), "interrupt", "{how}");
            p.act(&mut *say("click(1) is done, go on"));
            assert!(p.written.is_empty());
            p.hear(r#"{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming"}"#);
            assert_eq!(in_short(&p.told), ["ready", "script click(1)\ncli", "lost", "failed Other It broke off in the middle of a script."], "{how}");
            assert!(p.written.pop_front().unwrap().at("message.content").text().starts_with("click(1) is done"));
        }
    }
    #[test]
    fn two_scripts_at_once_and_the_first_is_the_last() {
        let mut on = answers(true);
        let mut p = awake(&mut on);
        p.act(&mut *say("do it"));
        p.written.clear();
        p.hear(&stream(START));
        begin_script(&mut p, "t1", r#"{"script":"a"}"#);
        begin_script(&mut p, "t2", r#"{"script":"b"}"#);
        p.hear(&call("t1", "a"));
        p.hear(&call("t2", "b"));
        p.hear(r#"{"type":"control_request","request_id":"h1","request":{"subtype":"hook_callback","tool_use_id":"t1"}}"#);
        let w: Vec<String> = p.written.drain(..).map(|j| j.at("response.response").to_string()).collect();
        assert!(w[0].contains("All steps done") && w[1].contains("isError") && w[1].contains("already over") && w[2].contains(r#""continue":false"#), "{w:?}");
        assert!(p.told.iter().any(|e| matches!(e, Event::ScriptLost { id } if id == "t2")));
        // The hook is not there: it is stopped by hand when it goes on.
        p.hear(&stream(START));
        assert_eq!(p.written.pop_front().unwrap().at("request.subtype").text(), "interrupt");
        p.hear(r#"{"type":"result","subtype":"error_during_execution","is_error":true}"#);
        assert_eq!(in_short(&p.told).last().unwrap(), "over by_us=false rounds=2");
    }
    #[test]
    fn a_tool_there_is_none_of_and_a_script_that_is_missing() {
        let mut on = answers(false);
        let mut p = awake(&mut on);
        p.act(&mut *say("do it"));
        p.written.clear();
        p.hear(r#"{"type":"control_request","request_id":"q1","request":{"subtype":"mcp_message","message":{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_act_batch","arguments":{"steps":[]}}}}}"#);
        p.hear(r#"{"type":"control_request","request_id":"q2","request":{"subtype":"mcp_message","message":{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"windfall","arguments":{"text":"x"}}}}}"#);
        p.hear(r#"{"type":"control_request","request_id":"q3","request":{"subtype":"something_new"}}"#);
        let w: Vec<Json> = p.written.drain(..).collect();
        assert!(w[..2].iter().all(|j| j.at("response.response.mcp_response.result.isError").is_true() && j.to_string().to_lowercase().contains("nothing was done")), "{w:?}");
        assert_eq!((w[2].at("response.subtype").text(), w[2].at("response.request_id").text()), ("error", "q3"));
        assert_eq!(in_short(&p.told), ["ready"]);
    }
    #[test]
    fn stopped_before_it_was_awake_and_gone_in_the_middle() {
        let mut on = answers(false);
        let mut p = Player::new(claude(), &mut on);
        p.act(&mut *say("do it"));
        p.act(&mut |t, o| t.stop(o));
        assert_eq!(in_short(&p.told), ["over by_us=true rounds=0"]);
        p.act(&mut *say("do that"));
        p.act(&mut |t, o| t.gone("some noise\nerror: getaddrinfo ENOTFOUND\n", o));
        assert_eq!(in_short(&p.told)[1..], ["failed Offline error: getaddrinfo ENOTFOUND"]);
        // After its last answer it is no fault that it ends.
        let mut on = answers(true);
        let mut p = awake(&mut on);
        p.act(&mut *say("do it"));
        p.hear(&call("t1", "a"));
        p.act(&mut |t, o| t.gone("", o));
        assert_eq!(in_short(&p.told).last().unwrap(), "over by_us=false rounds=0");
    }
    #[test]
    fn a_picture_and_more_thought() {
        let mut on = answers(false);
        let mut p = awake(&mut on);
        p.act(&mut |t, o| t.send(Message { text: "what is it?".into(), pictures: vec![vec![0x89, b'P', b'N', b'G']], thought: Some(Thought::Much) }, o).unwrap());
        assert_eq!(p.written.pop_front().unwrap().at("request.settings.effortLevel").text(), "high");
        let m = p.written.pop_front().unwrap();
        assert_eq!((m.at("message.content.0.source.media_type").text(), m.at("message.content.1.text").text(), m.get("priority").is_null()), ("image/png", "what is it?", true));
    }
}
