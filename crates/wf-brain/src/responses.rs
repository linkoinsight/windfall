//! The Responses protocol of OpenAI over HTTP, as others speak it too: with a key of the person's own, or a model on their own computer
//! (Ollama, llama.cpp, LM Studio …). Nothing is kept on the other side: all that was said goes along with every request.
//!
//! Once the last script is done no request is made any more, so a turn ends there without anybody having to be told.
use crate::pieces::{self, count, note, why_from};
use crate::talk::{Core, Out, Tongue, Turn};
use crate::{Event, Message, Part, Start, Thought, Why, chatgpt, mcp};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wf_base::json::{Json, PartialString};
use wf_base::net::{self, Request};
use wf_base::stop::Stop;
use wf_base::text::one_line;
use wf_base::{arr, obj};

/// Those that are taken when nobody chose, in this order, where they are offered.
const QUICKEST: [&str; 2] = ["gpt-6-luna", "gemini-helium"];
/// Where a key without an address belongs.
const OPENAI: &str = chatgpt::API;
/// A model on the person's own computer can take minutes until it is loaded.
const PATIENCE: i32 = 5 * 60_000;
const SILENT: Duration = Duration::from_secs(6 * 60);
/// A pass of the plan's that has less than this to go is changed when there is time, in milliseconds.
const IN_TIME: f64 = 15.0 * 60_000.0;
/// A model that asks for what is not there so often in a row does not know what it does.
const MOST_FAULTS: u32 = 5;
/// More pictures than that are not sent along with everything that is said; then all but the newest few are forgotten at once, since every
/// change to what was said before has it read anew.
const MOST_PICTURES: usize = 24;
const NEWEST_PICTURES: usize = 6;

/// Which request is wanted now. Another takes its place, or none.
pub(crate) struct Line(Mutex<(u64, Stop)>);
impl Line {
    fn new() -> Line { Line(Mutex::new((0, Stop::new()))) }
    fn lock(&self) -> std::sync::MutexGuard<'_, (u64, Stop)> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
    fn next(&self) -> u64 { let mut l = self.lock(); l.1.set(); *l = (l.0 + 1, Stop::new()); l.0 }
    /// What is being fetched is let go.
    pub fn cut(&self) { self.lock().1.set(); }
    fn stop_of(&self, n: u64) -> Option<Stop> { let l = self.lock(); (l.0 == n && !l.1.is_set()).then(|| l.1.clone()) }
}

pub(crate) enum Key { None, Own(String), /** The person's ChatGPT plan. */ Plan(chatgpt::Plan) }
pub(crate) struct Place { url: String, key: Key, is_here: bool }
/// Where somebody means, from as little as "localhost:11434".
pub(crate) fn place(address: Option<&str>, key: Option<&str>) -> Result<Place, (Why, String)> {
    let a = address.map(str::trim).filter(|a| !a.is_empty()).unwrap_or(OPENAI);
    let (scheme, rest) = a.split_once("://").map_or((None, a), |(s, r)| (Some(s.to_ascii_lowercase()), r));
    let rest = rest.trim_end_matches('/');
    let rest = ["/responses", "/chat/completions", "/models"].iter().find_map(|e| rest.strip_suffix(e)).unwrap_or(rest);
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    let (name, port) = match host.rsplit_once(':') { Some((n, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !p.is_empty() => (n, format!(":{p}")), _ => (host, String::new()) };
    if name.is_empty() || name.contains(['@', ' ', '\\', '?', '#']) { return Err((Why::Other, format!("{} is no address.", one_line(a, 80)))); }
    let is_here = name.eq_ignore_ascii_case("localhost") || name == "[::1]" || name.starts_with("127.") && name.bytes().all(|b| b == b'.' || b.is_ascii_digit());
    let scheme = scheme.unwrap_or_else(|| if is_here { "http" } else { "https" }.into());
    let key = key.map(str::trim).filter(|k| !k.is_empty()).map(String::from);
    if scheme != "https" && scheme != "http" { return Err((Why::Other, format!("{} is no address on the net.", one_line(a, 80)))); }
    if scheme == "http" && !is_here && key.is_some() { return Err((Why::Other, "The key would go over the net for everybody to read. Use an address that begins with https.".into())); }
    // Windows first asks at an address where such servers mostly do not listen, and waits for that.
    let name = if name.eq_ignore_ascii_case("localhost") { "127.0.0.1" } else { name };
    Ok(Place { url: format!("{scheme}://{name}{port}/{}", if path.is_empty() { "v1" } else { path }), key: key.map_or(Key::None, Key::Own), is_here })
}

struct Call { id: String, item: String, name: String, reader: PartialString, raw: String, said: usize, is_whole: bool, output: Option<Vec<Json>>, /** The group it belongs to, where tools stand in groups. */ group: Option<String> }

pub(crate) struct Responses {
    line: Arc<Line>, n: u64, name: String, is_here: bool, /** Paid by the person's ChatGPT plan, which has rules of its own. */ is_plan: bool, server: mcp::Server, script: String, rules: String, model: Option<String>, thought: Thought, now: Thought,
    /// All that was said, as the protocol writes it.
    said: Vec<Json>, sees: bool, /** So many of the levels of thought it did not know. */ below: usize,
    from: Instant, is_ready: bool, is_warming: bool, /** An answer is on its way. */ is_coming: bool,
    turn: Option<Turn>, waiting: VecDeque<Message>, calls: Vec<Call>, saying: String, is_thinking: bool, /** The last turn was stopped, and it does not know. */ was_stopped: bool, faults: u32, fault: Option<(Why, String)>,
}

type Started = (Box<dyn Tongue>, Arc<Line>, Place);
pub(crate) fn start(s: &Start) -> Result<Started, (Why, String)> {
    let place = if s.kin.id == crate::CHATGPT { Place { url: OPENAI.into(), key: Key::Plan(chatgpt::Plan::of_the_person()), is_here: false } } else { place(s.address.as_deref(), s.key.as_deref())? };
    let line = Arc::new(Line::new());
    Ok((Box::new(Responses::new(s, line.clone(), &place)), line, place))
}

/// Sends what the tongue wrote, one after the other, and gives it what comes back. Ends with the last of the lines.
pub(crate) fn ask_all(lines: Receiver<String>, line: &Line, place: &Place, core: &Core) {
    loop {
        let l = match (&place.key, lines.recv_timeout(Duration::from_secs(60))) {
            (_, Ok(l)) => l,
            (_, Err(RecvTimeoutError::Disconnected)) => return,
            // While nobody waits, so that no request has to.
            (Key::Plan(p), _) => { if let Err((w, _)) = p.pass(IN_TIME, &core.over) { note(format!("the pass could not be changed: {w:?}")); } continue; }
            _ => continue,
        };
        let j = Json::parse(&l).unwrap_or_default();
        let n = j.get("n").int().unwrap_or(0) as u64;
        let hear = |e: Json| { core.with(|t, o| t.heard(obj! { "n": n as i64, "event": e }, o)); };
        let body = j.get("body");
        let (url, text) = (format!("{}/{}", place.url, j.get("way").text()), if body.is_null() { String::new() } else { body.to_string() });
        let (mut tries, mut is_new) = (0, false);
        while let Some(stop) = line.stop_of(n) {
            let mut r = Request { method: if text.is_empty() { "GET" } else { "POST" }, url: &url, headers: vec![("Accept".into(), if text.is_empty() { "application/json" } else { "text/event-stream" }.into())], body: text.as_bytes(), patience: PATIENCE };
            if !text.is_empty() { r = r.header("Content-Type", "application/json"); }
            let key = match &place.key { Key::None => None, Key::Own(k) => Some(k.clone()), Key::Plan(p) => match p.pass(chatgpt::NEEDED, &stop) { Ok(k) => Some(k), Err((w, why)) => {
                if !stop.is_set() { hear(obj! { "type": "windfall.end", "status": match w { Why::SignedOut => 401, Why::Offline => 0, Why::Busy => 503, _ => 400 }, "why": &why, "rest": obj! { "error": obj! { "message": why } } }); }
                break;
            } } };
            if let Some(k) = key { r = r.header("Authorization", &format!("Bearer {k}")); }
            let (mut events, mut has_come) = (Events::default(), false);
            let end = net::send(&r, &stop, &mut |status, b, _| {
                events.push(b, &mut |e| if status < 400 { has_come = true; hear(e); });
                true
            });
            if stop.is_set() { break; }
            let (status, why) = match end { Ok(a) => (a.status, String::new()), Err(t) => (t.status, t.why) };
            let rest = events.rest();
            if let (401, false, Key::Plan(p)) = (status, is_new, &place.key) { is_new = true; p.is_no_good(); continue; }
            // Too much to do, or in the middle of being changed: that is over in a moment, mostly.
            if !has_come && tries < 2 && matches!(status, 408 | 429 | 500 | 502 | 503 | 504 | 529) && why_of(status, rest.get("error")) == Why::Busy {
                tries += 1;
                note(format!("it answered {status}, and is asked again"));
                if !stop.rest(Duration::from_millis(400 * 3u64.pow(tries - 1))) { break; }
                continue;
            }
            hear(obj! { "type": "windfall.end", "status": status as i64, "why": why, "rest": rest });
            break;
        }
    }
}

/// What comes in the form of server-sent events: "data: {…}", and an empty line after each. Whoever does not stream sends one object, and
/// that is what is left over.
#[derive(Default)]
struct Events { line: Vec<u8>, data: Vec<u8>, rest: Vec<u8> }
impl Events {
    fn push(&mut self, b: &[u8], each: &mut dyn FnMut(Json)) {
        for piece in b.split_inclusive(|&c| c == b'\n') {
            if self.line.len() + self.data.len() + piece.len() > crate::child::LONGEST { (self.line, self.data) = Default::default(); }
            self.line.extend_from_slice(piece);
            if piece.last() == Some(&b'\n') { let l = std::mem::take(&mut self.line); self.take(&l, each); }
        }
    }
    fn take(&mut self, l: &[u8], each: &mut dyn FnMut(Json)) {
        let l = l.strip_suffix(b"\n").unwrap_or(l);
        let l = l.strip_suffix(b"\r").unwrap_or(l);
        if let Some(d) = l.strip_prefix(b"data:") {
            if !self.data.is_empty() { self.data.push(b'\n'); }
            self.data.extend_from_slice(d.strip_prefix(b" ").unwrap_or(d));
        } else if l.is_empty() && !self.data.is_empty() {
            let d = std::mem::take(&mut self.data);
            if let Ok(j) = Json::parse(&String::from_utf8_lossy(&d)) { each(j); }
        } else if ![&b":"[..], b"event:", b"id:", b"retry:"].iter().any(|k| l.starts_with(k)) && self.rest.len() < 32 << 20 { self.rest.extend_from_slice(l); self.rest.push(b'\n'); }
    }
    fn rest(mut self) -> Json {
        let l = std::mem::take(&mut self.line);
        self.take(&l, &mut |_| ());
        // An event at the very end without the empty line after it.
        let text = if self.data.is_empty() { &self.rest } else { &self.data };
        let text = String::from_utf8_lossy(text);
        Json::parse(text.trim()).unwrap_or_else(|_| Json::Str(one_line(&text, 200)))
    }
}

fn why_of(status: u32, e: &Json) -> Why {
    let code = e.get("code").str().or(e.get("type").str()).unwrap_or("");
    match (status, code) {
        (_, "insufficient_quota" | "billing_hard_limit_reached" | "usage_limit_reached" | "subscription_sharing_usage_limit_exceeded") | (402, _) => Why::PlanUsedUp,
        (_, "context_length_exceeded") | (413, _) => Why::TooLong,
        (_, "invalid_api_key" | "subscription_sharing_invalid_user" | "chatpass_v2_scope_not_authorized" | "chatpass_v2_invalid_authorization_context") | (401, _) => Why::SignedOut,
        (_, "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable") => Why::Busy,
        (_, "subscription_sharing_user_not_eligible") => Why::Other,
        (_, "rate_limit_exceeded" | "server_is_overloaded" | "slow_down") => Why::Busy,
        (429, _) => match why_from(e.get("message").text()) { Why::PlanUsedUp => Why::PlanUsedUp, _ => Why::Busy },
        (400 | 403 | 404, _) => match why_from(e.get("message").text()) { w @ (Why::TooLong | Why::Refused | Why::PlanUsedUp) => w, _ => Why::Other },
        (500.., _) => match why_from(e.get("message").text()) { w @ (Why::TooLong | Why::PlanUsedUp) => w, _ => Why::Busy },
        _ => why_from(e.get("message").text()),
    }
}
/// From quick to thorough, and further on when a model does not know one. After the last nothing is said about it.
fn levels(t: Thought) -> &'static [&'static str] { match t { Thought::Auto | Thought::None => &["none", "minimal", "low"], Thought::Little => &["medium", "low"], Thought::Much => &["high", "medium"] } }

impl Responses {
    pub fn new(s: &Start, line: Arc<Line>, place: &Place) -> Responses {
        Responses {
            line, n: 0, name: if s.kin.name.is_empty() { "The model".into() } else { s.kin.name.clone() }, is_here: place.is_here, is_plan: matches!(place.key, Key::Plan(_)), server: mcp::of_tool(&s.tool), script: s.tool.script.clone(), rules: s.rules.clone(), model: s.model.clone().filter(|m| !m.is_empty()), thought: s.thought, now: s.thought,
            said: Vec::new(), sees: true, below: 0, from: Instant::now(), is_ready: false, is_warming: false, is_coming: false,
            turn: None, waiting: VecDeque::new(), calls: Vec::new(), saying: String::new(), is_thinking: false, was_stopped: false, faults: 0, fault: None,
        }
    }
    fn write(&mut self, way: &str, body: Option<Json>, o: &mut Out) {
        self.n = self.line.next();
        (self.is_coming, self.is_thinking) = (true, false);
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        o.write(obj! { "n": self.n as i64, "way": way }.with_some("body", body));
    }
    fn body(&self, input: Json) -> Json {
        let mut tools: Vec<Json> = self.server.list().get("tools").list().iter().map(|t| obj! { "type": "function", "name": t.get("name").clone(), "description": t.get("description").clone(), "parameters": t.get("inputSchema").clone(), "strict": false }).collect();
        // Loose ones are refused there.
        if self.is_plan { tools = vec![obj! { "type": "namespace", "name": &self.server.name.replace('-', "_"), "description": "What there is to work with on this computer.", "tools": tools }]; }
        obj! { "model": self.model.as_deref().unwrap_or(""), "instructions": &self.rules, "input": input, "tools": tools, "tool_choice": "auto", "parallel_tool_calls": false, "store": false, "stream": true }
            .with_some("reasoning", levels(self.now).get(self.below).map(|l| obj! { "effort": *l }))
    }
    fn ask(&mut self, o: &mut Out) {
        self.forget_pictures();
        let mut body = self.body(Json::List(self.said.clone()));
        // Its thoughts between two scripts are of use to it, and are nowhere but with us.
        if !self.is_here { body.set("include", arr!["reasoning.encrypted_content"]); }
        self.write("responses", Some(body), o);
    }
    fn picture(&self, p: &[u8]) -> Json { if self.sees { obj! { "type": "input_image", "image_url": pieces::data_url(p), "detail": "auto" } } else { blind() } }
    fn forget_pictures(&mut self) {
        let n: usize = self.said.iter().map(|m| m.get("content").list().iter().filter(|c| c.get("type").text() == "input_image").count()).sum();
        let mut too_many = match n { _ if !self.sees => n, 0..=MOST_PICTURES => 0, _ => n - NEWEST_PICTURES };
        let sees = self.sees;
        for m in &mut self.said {
            if too_many == 0 { return; }
            let Json::Map(m) = m else { continue };
            for c in m.iter_mut().filter(|(k, _)| k == "content").filter_map(|(_, v)| if let Json::List(l) = v { Some(l) } else { None }).flatten() {
                if too_many > 0 && c.get("type").text() == "input_image" { *c = if sees { obj! { "type": "input_text", "text": "(An older picture.)" } } else { blind() }; too_many -= 1; }
            }
        }
    }

    /// Whatever is next: the answers to its scripts, what was said meanwhile, or the end.
    fn go_on(&mut self, o: &mut Out) {
        if !self.is_ready || self.is_coming || self.calls.iter().any(|c| c.output.is_none()) { return; }
        let has_answers = !self.calls.is_empty();
        self.settle();
        if !has_answers && self.waiting.is_empty() { if self.turn.is_some() { self.over(o); } return; }
        for m in std::mem::take(&mut self.waiting) {
            if let Some(t) = m.thought { self.now = t; }
            let text = if std::mem::take(&mut self.was_stopped) { format!("{}\n\n{}", pieces::STOPPED, m.text) } else { m.text };
            let mut content = vec![obj! { "type": "input_text", "text": text }];
            content.extend(m.pictures.iter().map(|p| self.picture(p)));
            self.said.push(obj! { "type": "message", "role": "user", "content": Json::List(content) });
        }
        self.turn.get_or_insert_with(Turn::new);
        self.ask(o);
    }
    /// What it said and what came of its scripts is written down, so that it knows of it the next time.
    fn settle(&mut self) {
        self.write_down_words();
        for c in std::mem::take(&mut self.calls) {
            if !c.is_whole { continue; }
            let parts = c.output.unwrap_or_else(|| vec![obj! { "type": "input_text", "text": "Not done: it was stopped before." }]);
            let is_text = |p: &&Json| p.get("type").text() == "input_text";
            self.said.push(obj! { "type": "function_call", "call_id": &c.id, "name": &c.name, "arguments": &c.raw }.with_some("namespace", c.group));
            self.said.push(obj! { "type": "function_call_output", "call_id": &c.id, "output": parts.iter().filter(is_text).map(|p| p.get("text").text()).collect::<Vec<_>>().join("\n") });
            // Not all take pictures as what came of a call. All that take any take them from the person.
            let pictures: Vec<Json> = parts.iter().filter(|p| !is_text(p)).cloned().collect();
            if !pictures.is_empty() { self.said.push(obj! { "type": "message", "role": "user", "content": Json::List(std::iter::once(obj! { "type": "input_text", "text": "What the screen showed then:" }).chain(pictures).collect()) }); }
        }
    }
    fn write_down_words(&mut self) { let t = std::mem::take(&mut self.saying); if !t.is_empty() { self.said.push(obj! { "type": "message", "role": "assistant", "content": arr![obj! { "type": "output_text", "text": t }] }); } }

    fn over(&mut self, o: &mut Out) {
        for c in &self.calls { if c.output.is_none() && c.said > 0 { o.tell(Event::ScriptLost { id: c.id.clone() }); } }
        self.settle();
        (self.is_coming, self.faults, self.now) = (false, 0, self.thought);
        let Some(turn) = self.turn.take() else { return };
        match self.fault.take() { Some((why, t)) if turn.ending.is_none() => o.tell(Event::Failed(why, t)), _ => o.tell(Event::Over { cost: turn.cost(), by_us: turn.ending.is_some_and(|e| !e.done) }) }
        self.go_on(o);
    }
    fn fail(&mut self, why: Why, t: String, o: &mut Out) { self.fault = Some((why, t)); self.turn.get_or_insert_with(Turn::new); self.over(o); }

    fn call(&mut self, e: &Json) -> Option<&mut Call> {
        let item = e.get("item_id").text();
        // Some give no names to the parts. Then it is the one that is being written.
        let i = self.calls.iter().rposition(|c| !item.is_empty() && c.item == item).or_else(|| if item.is_empty() { self.calls.iter().rposition(|c| !c.is_whole) } else { None })?;
        self.calls.get_mut(i)
    }
    fn begun(&mut self, i: &Json) {
        let id = i.get("call_id").str().or(i.get("id").str()).filter(|i| !i.is_empty()).map_or_else(pieces::fresh_name, String::from);
        if self.calls.iter().any(|c| c.id == id) { return; }
        self.write_down_words();
        self.calls.push(Call { id, item: i.get("id").text().into(), name: i.get("name").text().into(), reader: PartialString::new(&self.script), raw: String::new(), said: 0, is_whole: false, output: None, group: i.get("namespace").str().map(String::from) });
    }
    fn piece(&mut self, e: &Json, o: &mut Out) {
        let is_ours = |n: &str, s: &mcp::Server| s.tools.iter().any(|t| t.name == n);
        let server = self.server.clone();
        let Some(c) = self.call(e) else { return };
        if c.is_whole { return; }
        let d = e.get("delta").text();
        c.raw.push_str(d);
        if !is_ours(&c.name, &server) { return; }
        let piece = c.reader.push(d);
        c.said += piece.len();
        if !piece.is_empty() { o.tell(Event::Script { id: c.id.clone(), piece: piece.into() }); }
    }
    /// That was all of one. `given` is what it is called with, whole, where that is said once more.
    fn whole(&mut self, e: &Json, given: Option<&str>, o: &mut Out) {
        let (server, script) = (self.server.clone(), self.script.clone());
        let Some(c) = self.call(e) else { return };
        if c.is_whole { return; }
        c.is_whole = true;
        if let Some(g) = given.filter(|g| !g.is_empty()) { c.raw = g.into(); }
        let args = Json::parse(&c.raw);
        // What cannot be read would be refused when it is sent back to those who wrote it.
        if args.is_err() { c.raw = "{}".into(); }
        let no = if !server.tools.iter().any(|t| t.name == c.name) { server.unknown(&c.name) } else { match args.as_ref().ok().and_then(|a| a.get(&script).str()) {
            Some(whole) => {
                if c.said < whole.len() && let Some(rest) = whole.strip_prefix(c.reader.so_far()) { o.tell(Event::Script { id: c.id.clone(), piece: rest.into() }); }
                c.said = whole.len().max(1);
                o.tell(Event::ScriptEnd { id: c.id.clone(), whole: whole.into() });
                self.faults = 0;
                return;
            }
            None => format!("Nothing was done: it takes one text, \"{script}\", and that was not there."),
        } };
        if std::mem::take(&mut c.said) > 0 { o.tell(Event::ScriptLost { id: c.id.clone() }); }
        c.output = Some(vec![obj! { "type": "input_text", "text": no }]);
        self.faults += 1;
    }
    /// One part of the answer is whole, as it is to be written down.
    fn item(&mut self, i: &Json, o: &mut Out) {
        match i.get("type").text() {
            "function_call" => { self.begun(i); let id = i.get("id").text(); self.whole(&if id.is_empty() { Json::Null } else { obj! { "item_id": id } }, i.get("arguments").str(), o); }
            "message" if self.saying.is_empty() => {
                let t: String = i.get("content").list().iter().map(|c| c.get("text").str().or(c.get("refusal").str()).unwrap_or("")).collect();
                if !t.is_empty() { self.says(&t, o); self.write_down_words(); }
            }
            "message" => self.write_down_words(),
            "reasoning" if i.get("encrypted_content").str().is_some() => { self.write_down_words(); let mut i = i.clone(); i.remove("status"); self.said.push(i); }
            _ => {}
        }
    }
    fn says(&mut self, t: &str, o: &mut Out) {
        if t.is_empty() { return; }
        if let Some(turn) = &mut self.turn { turn.first_word(); turn.has_said = true; }
        self.saying.push_str(t);
        o.tell(Event::Says(t.into()));
    }

    fn event(&mut self, e: &Json, o: &mut Out) {
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); }
        match e.get("type").text() {
            "response.output_item.added" => match e.at("item.type").text() {
                "function_call" => { if let Some(t) = &mut self.turn { t.first_word(); } self.begun(e.get("item")); }
                "reasoning" => if !std::mem::replace(&mut self.is_thinking, true) { o.tell(Event::Thinks); },
                _ => {}
            },
            "response.function_call_arguments.delta" => self.piece(e, o),
            "response.function_call_arguments.done" => self.whole(e, e.get("arguments").str(), o),
            "response.output_text.delta" | "response.refusal.delta" => self.says(e.get("delta").text(), o),
            "response.output_item.done" => self.item(e.get("item"), o),
            "response.completed" | "response.incomplete" | "response.done" => {
                let r = e.get("response");
                self.used(r.get("usage"));
                // Whoever does not stream tells all of it here for the first time.
                let is_new = self.calls.is_empty() && !self.turn.as_ref().is_some_and(|t| t.has_said) || e.get("windfall").is_true();
                if is_new { for i in r.get("output").list() { self.item(i, o); } }
                match r.at("incomplete_details.reason").text() {
                    "" => {}
                    "content_filter" => return self.fail(Why::Refused, format!("{} does not want to do this.", self.name), o),
                    _ => return self.fail(Why::TooLong, format!("{} was cut off: its answer became too long.", self.name), o),
                }
                if self.calls.iter().any(|c| !c.is_whole) { return self.fail(Why::Other, "It broke off in the middle of a script.".into(), o); }
                self.is_coming = false;
                if self.faults >= MOST_FAULTS { return self.fail(Why::Other, format!("{} asks for tools that are not there, again and again.", self.name), o); }
                self.go_on(o);
            }
            "response.failed" | "error" => {
                let x = if e.at("response.error").is_null() { if e.get("error").is_null() { e } else { e.get("error") } } else { e.at("response.error") };
                self.wrong(200, x, o);
            }
            _ => {}
        }
    }
    fn used(&mut self, u: &Json) {
        let Some(t) = &mut self.turn else { return };
        let again = count(u.get("input_tokens_details"), "cached_tokens");
        t.rounds += 1;
        t.read += count(u, "input_tokens").saturating_sub(again);
        t.read_again += again;
        t.written += count(u, "output_tokens");
    }

    /// It would not. Where that is about something that can be left out, it is asked again without that.
    fn wrong(&mut self, status: u32, e: &Json, o: &mut Out) {
        let (m, about) = (e.get("message").str().or(e.str()).unwrap_or(""), format!("{} {}", e.get("param").text(), e.get("message").text()).to_lowercase());
        let nothing_told = self.calls.is_empty() && self.saying.is_empty();
        if matches!(status, 400 | 422 | 500) && nothing_told {
            if self.below < levels(self.now).len() && ["reasoning", "effort", "think"].iter().any(|w| about.contains(w)) { self.below += 1; return self.ask(o); }
            if self.sees && about.contains("image") && self.said.iter().any(|m| m.get("content").list().iter().any(|c| c.get("type").text() == "input_image")) { note("it takes no pictures"); self.sees = false; return self.ask(o); }
        }
        let why = why_of(status, e);
        let t = match why {
            // Their words about a key can have some of it in them.
            Why::SignedOut => self.no_entry().into(),
            _ if status == 404 && !about.contains("model") => format!("{} is reached, and does not speak the way Windfall does (Responses).", self.name),
            _ if m.is_empty() => format!("{} answered with the number {status}.", self.name),
            _ => one_line(m, 300),
        };
        self.fail(why, t, o);
    }

    fn no_entry(&self) -> &'static str { if self.is_plan { "Sign in with ChatGPT again, and allow Windfall to use your plan." } else { "The key was not accepted." } }

    /// The names of its models have come, or not.
    fn hello(&mut self, status: u32, why: &str, j: &Json, o: &mut Out) {
        let give_up = |me: &mut Self, w: Why, t: String, o: &mut Out| { me.waiting.clear(); me.fail(w, t, o); o.give_up = true; };
        match status {
            0 => return give_up(self, Why::Offline, format!("{} is not reached: {why}.", self.name), o),
            401 | 403 => { let t = self.no_entry().into(); return give_up(self, Why::SignedOut, t, o) }
            _ => {}
        }
        if self.model.is_none() {
            let all: Vec<&str> = j.get("data").list().iter().filter_map(|m| m.get("id").str()).chain(j.get("models").list().iter().filter(|m| m.get("visibility").text() == "list").filter_map(|m| m.get("slug").str())).collect();
            let last = |m: &str| m.rsplit('/').next().unwrap_or(m).to_string();
            let quick = QUICKEST.iter().find_map(|q| all.iter().find(|m| last(m) == *q));
            // On the person's own computer it is what they have fetched. Among hundreds somebody else offers, guessing can cost them money.
            let first = || all.iter().find(|m| (self.is_here || self.is_plan) && !m.to_lowercase().contains("embed"));
            self.model = quick.or_else(first).map(|m| m.to_string());
            if self.model.is_none() { let n = all.len(); return give_up(self, Why::Other, if n == 0 { format!("{} has no model yet.", self.name) } else { format!("Choose which model {} is to use: there are {n}.", self.name) }, o); }
        }
        // It is loaded, and has read what stays the same, before anybody speaks. Elsewhere that would cost, and there it is loaded.
        if self.is_here { self.is_warming = true; let b = self.body(arr![obj! { "type": "message", "role": "user", "content": arr![obj! { "type": "input_text", "text": "." }] }]).with("max_output_tokens", 1); return self.write("responses", Some(b), o); }
        self.awake(o);
    }
    fn awake(&mut self, o: &mut Out) {
        (self.is_ready, self.is_coming, self.is_warming) = (true, false, false);
        o.tell(Event::Ready { session: None, model: self.model.clone(), models: Vec::new() });
        self.go_on(o);
    }
}
fn blind() -> Json { obj! { "type": "input_text", "text": "(A picture was here, and this model takes none.)" } }

impl Tongue for Responses {
    fn begin(&mut self, o: &mut Out) { self.from = Instant::now(); self.write("models", None, o); }
    fn heard(&mut self, j: Json, o: &mut Out) {
        // Something of a request that nobody waits for any more.
        if j.get("n").int() != Some(self.n as i64) || !self.is_coming { return; }
        let e = j.get("event");
        let is_end = e.get("type").text() == "windfall.end";
        let (status, rest) = (e.get("status").int().unwrap_or(0) as u32, e.get("rest"));
        if !self.is_ready {
            if !is_end { return; }
            if self.is_warming {
                // The first true request shows what is wrong, if anything. What it does not know of thought is told here already.
                let about = rest.at("error.message").text().to_lowercase();
                if status == 400 && self.below < levels(self.now).len() && ["reasoning", "effort", "think"].iter().any(|w| about.contains(w)) { self.below += 1; return self.hello(200, "", &Json::Null, o); }
                return self.awake(o);
            }
            return self.hello(status, e.get("why").text(), rest, o);
        }
        if !is_end { return self.event(e, o); }
        if status == 0 { return self.fail(Why::Offline, format!("{} is not reached: {}.", self.name, e.get("why").text()), o); }
        if status >= 400 { return self.wrong(status, if rest.get("error").is_null() { rest } else { rest.get("error") }, o); }
        // It did not stream, and all of it is there at once.
        if rest.has("output") { return self.event(&obj! { "type": "response.completed", "response": rest.clone(), "windfall": true }, o); }
        if self.is_coming { self.fail(Why::Offline, format!("{} broke off in the middle.", self.name), o); }
    }
    fn send(&mut self, m: Message, o: &mut Out) -> Result<(), Why> {
        self.turn.get_or_insert_with(Turn::new);
        self.waiting.push_back(m);
        self.go_on(o);
        Ok(())
    }
    fn answer(&mut self, id: &str, parts: Vec<Part>, last: bool, o: &mut Out) -> Result<(), Why> {
        let output = parts.iter().map(|p| match p { Part::Text(t) => obj! { "type": "input_text", "text": t }, Part::Picture(b) => self.picture(b) }).collect();
        let c = self.calls.iter_mut().find(|c| c.id == id && c.output.is_none()).ok_or(Why::Other)?;
        if !c.is_whole { return Err(Why::Busy); }
        c.output = Some(output);
        if let Some(t) = &mut self.turn { t.heard = Instant::now(); if last { t.end(true); } }
        if last { self.over(o); } else { self.go_on(o); }
        Ok(())
    }
    fn allow(&mut self, _id: &str, _yes: bool, _why: &str, _o: &mut Out) -> Result<(), Why> { Err(Why::Other) }
    fn stop(&mut self, o: &mut Out) {
        self.waiting.clear();
        let Some(t) = &mut self.turn else { return };
        t.end(false);
        self.was_stopped = !self.said.is_empty();
        if self.is_ready { self.line.cut(); }
        self.over(o);
    }
    fn set(&mut self, model: Option<&str>, thought: Thought, _o: &mut Out) {
        if let Some(m) = model.filter(|m| self.model.as_deref() != Some(m)) { self.model = Some(m.into()); (self.below, self.sees) = (0, true); }
        if thought != self.thought { self.below = 0; }
        self.thought = thought;
        if self.turn.is_none() { self.now = thought; }
    }
    fn afresh(&mut self, o: &mut Out) {
        self.stop(o);
        self.said.clear();
        self.was_stopped = false;
        if self.is_ready { o.tell(Event::Ready { session: None, model: self.model.clone(), models: Vec::new() }); }
    }
    fn until(&self) -> Option<Instant> {
        if !self.is_ready { return Some(self.from + SILENT); }
        self.turn.as_ref().filter(|_| self.is_coming).map(|t| t.heard + SILENT)
    }
    fn late(&mut self, o: &mut Out) {
        self.line.cut();
        self.waiting.clear();
        let is_ready = self.is_ready;
        self.fail(Why::Busy, format!("{} has not said anything for a long time.", self.name), o);
        if !is_ready { o.give_up = true; }
    }
    fn gone(&mut self, _last: &str, _o: &mut Out) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::in_short;
    use crate::{Brain, Kin, Tool};
    use std::io::{BufRead, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::{Receiver, channel};

    /// What the server was asked, and the line on which it is told what to answer.
    struct Asked { head: String, body: Json, back: TcpStream }
    impl Asked {
        fn whole(mut self, status: u32, body: &str) { let _ = self.back.write_all(format!("HTTP/1.1 {status} x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()); }
        fn stream(mut self) -> Stream { let _ = self.back.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n: OPENROUTER PROCESSING\r\n\r\n".replace_first()); Stream(self.back) }
    }
    trait First { fn replace_first(&self) -> &[u8]; }
    impl First for [u8] { fn replace_first(&self) -> &[u8] { let n = self.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4; &self[..n] } }
    struct Stream(TcpStream);
    impl Stream {
        fn raw(&mut self, t: &str) { let _ = self.0.write_all(format!("{:x}\r\n{t}\r\n", t.len()).as_bytes()); let _ = self.0.flush(); }
        fn say(&mut self, j: &str) { self.raw(&format!("event: x\ndata: {j}\n\n")); }
        fn end(mut self) { let _ = self.0.write_all(b"0\r\n\r\n"); }
    }
    /// A server that gives what it is asked to the test.
    fn server() -> (String, Receiver<Asked>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, (tell, asked)) = (format!("localhost:{}", l.local_addr().unwrap().port()), channel());
        std::thread::spawn(move || for s in l.incoming() {
            let Ok(s) = s else { return };
            let mut r = std::io::BufReader::new(s.try_clone().unwrap());
            let (mut head, mut n) = (String::new(), 0);
            loop {
                let mut l = String::new();
                if r.read_line(&mut l).unwrap_or(0) == 0 || l == "\r\n" { break; }
                if let Some(v) = l.to_lowercase().strip_prefix("content-length:") { n = v.trim().parse().unwrap(); }
                head += &l;
            }
            let mut b = vec![0u8; n];
            r.read_exact(&mut b).unwrap();
            if tell.send(Asked { head, body: Json::parse(&String::from_utf8(b).unwrap()).unwrap_or_default(), back: s }).is_err() { return; }
        });
        (at, asked)
    }
    fn begin(at: &str, key: Option<&str>) -> (Arc<dyn Brain>, Receiver<Event>) {
        let s = Start { kin: Kin { id: crate::NET.into(), name: "It".into(), ..Kin::default() }, rules: "Be quick.".into(), address: Some(at.into()), key: key.map(String::from), tool: Tool { name: "windfall".into(), about: "Does it.".into(), script: "script".into(), ..Tool::default() }, ..Start::default() };
        let (tell, heard) = channel();
        (crate::start(s, Box::new(move |e| { let _ = tell.send(e); })).map_err(|e| panic!("{e:?}")).unwrap(), heard)
    }
    /// Until the first of these, or the end of a turn.
    fn until(heard: &Receiver<Event>, is: impl Fn(&Event) -> bool) -> Vec<Event> { let mut all = Vec::new(); loop { let e = heard.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("nothing more after {all:?}")); let done = is(&e); all.push(e); if done { return all; } } }
    fn is_over(e: &Event) -> bool { matches!(e, Event::Over { .. } | Event::Failed(..)) }
    fn say(b: &Arc<dyn Brain>, t: &str) { b.send(Message { text: t.into(), ..Message::default() }).unwrap(); }
    /// Awake, on the person's own computer.
    fn awake() -> (Arc<dyn Brain>, Receiver<Event>, Receiver<Asked>) {
        let (at, asked) = server();
        let (b, heard) = begin(&at, None);
        let q = asked.recv().unwrap();
        assert!(q.head.starts_with("GET /v1/models ") && !q.head.contains("Authorization"), "{}", q.head);
        q.whole(200, r#"{"object":"list","data":[{"id":"nomic-embed-text"},{"id":"small:8b"}]}"#);
        // It is loaded before anybody speaks, and what it does not know is left out from then on.
        let q = asked.recv().unwrap();
        assert_eq!((q.body.get("model").text(), q.body.get("max_output_tokens").int(), q.body.at("reasoning.effort").text()), ("small:8b", Some(1), "none"));
        q.whole(400, r#"{"error":{"message":"\"small:8b\" does not support thinking","type":"invalid_request_error"}}"#);
        let q = asked.recv().unwrap();
        assert_eq!(q.body.at("reasoning.effort").text(), "minimal");
        q.whole(200, r#"{"object":"response","output":[]}"#);
        assert!(matches!(until(&heard, |_| true).last(), Some(Event::Ready { model: Some(m), .. }) if m == "small:8b"));
        (b, heard, asked)
    }
    const CALL: &str = r#"{"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"windfall","arguments":""}}"#;
    fn delta(t: &str) -> String { obj! { "type": "response.function_call_arguments.delta", "item_id": "fc_1", "output_index": 0, "delta": t }.to_string() }
    const DONE: &str = r#"{"type":"response.completed","response":{"output":[{"type":"message","content":[{"type":"output_text","text":"not told twice"}]}],"usage":{"input_tokens":100,"input_tokens_details":{"cached_tokens":80},"output_tokens":7}}}"#;

    #[test]
    fn a_script_is_done_while_it_is_written_and_the_last_ends_it() {
        let (b, heard, asked) = awake();
        say(&b, "open a and b");
        let q = asked.recv().unwrap();
        assert!(q.head.starts_with("POST /v1/responses "));
        assert_eq!((q.body.get("instructions").text(), q.body.at("input.0.content.0.text").text(), q.body.at("tools.0.name").text(), q.body.at("tools.0.parameters.required.0").text(), q.body.get("store").bool()), ("Be quick.", "open a and b", "windfall", "script", Some(false)));
        let mut s = q.stream();
        s.raw(": OPENROUTER PROCESSING\n\n");
        s.say(CALL);
        s.say(&delta("{\"script\":\"open("));
        // Every piece is there at once, not when there is more.
        let told = until(&heard, |e| matches!(e, Event::Script { .. }));
        assert_eq!(in_short(&told), ["script open("]);
        // In the middle of a letter.
        let whole = delta("å)\\nopen(b)\"}");
        let text = format!("data: {whole}\n\n");
        let at = text.find('å').unwrap() + 1;
        let _ = s.0.write_all(format!("{:x}\r\n", text.len()).as_bytes());
        let _ = s.0.write_all(&text.as_bytes()[..at]);
        std::thread::sleep(Duration::from_millis(30));
        let _ = s.0.write_all(&text.as_bytes()[at..]);
        let _ = s.0.write_all(b"\r\n");
        s.say(&obj! { "type": "response.function_call_arguments.done", "item_id": "fc_1", "arguments": "{\"script\":\"open(å)\\nopen(b)\"}" }.to_string());
        let told = until(&heard, |e| matches!(e, Event::ScriptEnd { .. }));
        assert_eq!(in_short(&told), ["script å)\nopen(b)", "whole open(å)\nopen(b)"]);
        b.answer("call_1", vec![Part::Text("ok".into()), Part::Picture(vec![0x89, b'P', b'N', b'G'])], false).unwrap();
        s.say(r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"function_call","id":"fc_1","call_id":"call_1","name":"windfall","arguments":"{}"}}"#);
        s.say(DONE);
        // What came of it goes along with all that was said.
        let q = asked.recv().unwrap();
        let input = q.body.get("input").list();
        assert_eq!(input.iter().map(|i| i.get("type").text()).collect::<Vec<_>>(), ["message", "function_call", "function_call_output", "message"]);
        assert_eq!((input[1].get("arguments").text(), input[2].get("output").text(), input[3].at("content.1.image_url").text()), ("{\"script\":\"open(å)\\nopen(b)\"}", "ok", "data:image/png;base64,iVBORw=="));
        s.end();
        let mut s = q.stream();
        s.say(&CALL.replace("call_1", "call_2"));
        s.say(&delta("{\"script\":\"done()\"}"));
        s.say(&obj! { "type": "response.function_call_arguments.done", "item_id": "fc_1", "arguments": "{\"script\":\"done()\"}" }.to_string());
        let told = until(&heard, |e| matches!(e, Event::ScriptEnd { .. }));
        let Some(Event::ScriptEnd { id, .. }) = told.last() else { panic!() };
        assert_eq!(id, "call_2");
        let from = Instant::now();
        b.answer(id, vec![Part::Text("ok".into())], true).unwrap();
        let told = until(&heard, is_over);
        assert!(matches!(&told[..], [Event::Over { by_us: false, cost }] if (cost.read, cost.read_again, cost.written, cost.rounds) == (20, 80, 7, 1)), "{told:?}");
        println!("over after {:?}", from.elapsed());
        s.say(DONE);
        s.end();
        // Nothing more was asked for until there is something new to say.
        assert!(asked.recv_timeout(Duration::from_millis(150)).is_err());
        say(&b, "and now?");
        let q = asked.recv().unwrap();
        assert_eq!(q.body.get("input").list().iter().map(|i| i.get("type").text()).collect::<Vec<_>>(), ["message", "function_call", "function_call_output", "message", "function_call", "function_call_output", "message"]);
        let mut s = q.stream();
        s.say(r#"{"type":"response.output_text.delta","item_id":"m","delta":"All "}"#);
        s.say(r#"{"type":"response.output_text.delta","item_id":"m","delta":"done."}"#);
        s.say(DONE);
        s.end();
        assert_eq!(in_short(&until(&heard, is_over)), ["says All done.", "over by_us=false rounds=1"]);
        // It forgets.
        b.afresh();
        say(&b, "hello");
        assert_eq!(asked.recv().unwrap().body.get("input").list().len(), 1);
        b.end();
        until(&heard, |e| matches!(e, Event::Gone));
    }
    #[test]
    fn it_does_not_stream_and_asks_for_what_is_not_there() {
        let (b, heard, asked) = awake();
        say(&b, "go");
        asked.recv().unwrap().whole(200, r#"{"object":"response","output":[{"type":"function_call","id":"a","call_id":"a","name":"click","arguments":"{\"x\":1}"},{"type":"function_call","id":"b","call_id":"b","name":"windfall","arguments":"{\"text\":1}"}]}"#);
        let q = asked.recv().unwrap();
        assert!(q.body.at("input.2.output").text().contains("nothing was done") && q.body.at("input.4.output").text().contains("Nothing was done"), "{}", q.body);
        q.whole(200, r#"{"object":"response","output":[{"type":"function_call","id":"c","call_id":"c","name":"windfall","arguments":"{\"script\":\"read()\"}"}]}"#);
        assert_eq!(in_short(&until(&heard, |e| matches!(e, Event::ScriptEnd { .. }))), ["script read()", "whole read()"]);
        b.answer("c", vec![], false).unwrap();
        // It never learns. That is not let go on for ever.
        for n in 0..MOST_FAULTS { asked.recv().unwrap().whole(200, &format!(r#"{{"object":"response","output":[{{"type":"function_call","id":"d{n}","call_id":"d{n}","name":"click","arguments":"{{}}"}}]}}"#)); }
        let told = until(&heard, is_over);
        assert!(matches!(&told[..], [Event::Failed(Why::Other, t)] if t.contains("again and again")), "{told:?}");
    }
    #[test]
    fn it_breaks_off_is_stopped_and_is_too_busy() {
        let (b, heard, asked) = awake();
        say(&b, "go");
        let mut s = asked.recv().unwrap().stream();
        s.say(CALL);
        s.say(&delta("{\"script\":\"open(a)\\nop"));
        until(&heard, |e| matches!(e, Event::Script { .. }));
        assert_eq!(b.answer("call_1", vec![], true), Err(Why::Busy));
        drop(s);
        let told = in_short(&until(&heard, is_over));
        assert!(told[0] == "lost" && told[1].starts_with("failed Offline"), "{told:?}");
        // The half of it is not sent back.
        say(&b, "again");
        let q = asked.recv().unwrap();
        assert_eq!(q.body.get("input").list().len(), 2);
        let mut s = q.stream();
        s.say(r#"{"type":"response.output_text.delta","delta":"Well"}"#);
        until(&heard, |e| matches!(e, Event::Says(_)));
        let from = Instant::now();
        b.stop();
        assert_eq!(in_short(&until(&heard, is_over)), ["over by_us=true rounds=0"]);
        assert!(from.elapsed() < Duration::from_millis(50), "{:?}", from.elapsed());
        // Whatever is still to come belongs to nobody. And one that is too busy is asked again.
        s.say(r#"{"type":"response.output_text.delta","delta":" then"}"#);
        say(&b, "third");
        asked.recv().unwrap().whole(503, r#"{"error":{"message":"overloaded"}}"#);
        let q = asked.recv().unwrap();
        assert_eq!((q.body.at("input.2.content.0.text").text(), q.body.at("input.3.content.0.text").text()), ("Well", format!("{}\n\nthird", pieces::STOPPED).as_str()));
        q.whole(429, r#"{"error":{"code":"insufficient_quota","message":"You exceeded your current quota"}}"#);
        let told = until(&heard, is_over);
        assert!(matches!(&told[..], [Event::Failed(Why::PlanUsedUp, _)]), "{told:?}");
        // It takes no pictures: it is asked again without.
        b.send(Message { text: "look".into(), pictures: vec![vec![1, 2, 3]], thought: Some(Thought::Much) }).unwrap();
        let q = asked.recv().unwrap();
        assert_eq!((q.body.at("input.4.content.1.type").text(), q.body.at("reasoning.effort").text()), ("input_image", "medium"));
        q.whole(400, r#"{"error":{"message":"this model does not support image input"}}"#);
        let q = asked.recv().unwrap();
        assert_eq!(q.body.at("input.4.content.1.type").text(), "input_text");
        q.whole(400, r#"{"error":{"code":"context_length_exceeded","message":"too much"}}"#);
        let told = until(&heard, is_over);
        assert!(matches!(&told[..], [Event::Failed(Why::TooLong, _)]), "{told:?}");
    }
    /// Paid by the person's plan: a pass that is refused is changed, tools stand in a group, and the limit is told as what it is.
    #[test]
    fn with_a_plan() {
        let (at, asked) = server();
        let mut p = place(Some(&at), None).map_err(|e| e.1).unwrap();
        let plan = || chatgpt::Plan { auth: format!("http://{}", at.replace("localhost", "127.0.0.1")), file: std::env::temp_dir().join(format!("wf-plan-{}", std::process::id())), open: |_| false };
        plan().pretend("access-1", "refresh-1");
        (p.key, p.is_here) = (Key::Plan(plan()), false);
        let s = Start { tool: Tool { name: "windfall".into(), script: "script".into(), ..Tool::default() }, ..Start::default() };
        let (line, (tell, heard)) = (Arc::new(Line::new()), channel());
        let b: Arc<dyn Brain> = Arc::new(crate::talk::Talk(crate::talk::over_net(Box::new(Responses::new(&s, line.clone(), &p)), line, p, Box::new(move |e| { let _ = tell.send(e); })).map_err(|e| e.1).unwrap()));
        let q = asked.recv().unwrap();
        assert!(q.head.contains("Bearer access-1"));
        q.whole(401, r#"{"detail":"no"}"#);
        let q = asked.recv().unwrap();
        assert!(q.head.starts_with("POST /api/accounts/oauth/token"), "{}", q.head);
        q.whole(200, r#"{"access_token":"access-2","refresh_token":"refresh-2","expires_in":3600}"#);
        let q = asked.recv().unwrap();
        assert!(q.head.contains("Bearer access-2"));
        q.whole(200, r#"{"models":[{"slug":"hidden","visibility":"none"},{"slug":"gpt-7","visibility":"list"}]}"#);
        assert!(matches!(until(&heard, |_| true).last(), Some(Event::Ready { model: Some(m), .. }) if m == "gpt-7"));
        say(&b, "go");
        let q = asked.recv().unwrap();
        assert_eq!((q.body.at("tools.0.type").text(), q.body.at("tools.0.tools.0.name").text()), ("namespace", "windfall"));
        let mut st = q.stream();
        st.say(&CALL.replace("\"name\"", "\"namespace\":\"g\",\"name\""));
        st.say(&obj! { "type": "response.function_call_arguments.done", "item_id": "fc_1", "arguments": "{\"script\":\"a\"}" }.to_string());
        until(&heard, |e| matches!(e, Event::ScriptEnd { .. }));
        b.answer("call_1", vec![], true).unwrap();
        until(&heard, is_over);
        say(&b, "more");
        let q = asked.recv().unwrap();
        assert_eq!(q.body.at("input.1.namespace").text(), "g");
        let mut st = q.stream();
        st.say(r#"{"type":"response.failed","response":{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"limit"}}}"#);
        let told = until(&heard, is_over);
        assert!(matches!(&told[..], [Event::Failed(Why::PlanUsedUp, _)]), "{told:?}");
        let _ = std::fs::remove_file(plan().file);
    }
    #[test]
    fn the_key_and_where_it_goes() {
        assert_eq!(["localhost:11434", "http://127.0.0.1:8080/", "https://a.example/api/v1/responses", "a.example"].map(|a| place(Some(a), None).map(|p| p.url).map_err(|e| e.1).unwrap()), ["http://127.0.0.1:11434/v1", "http://127.0.0.1:8080/v1", "https://a.example/api/v1", "https://a.example/v1"]);
        assert!(matches!(place(None, Some(" k ")), Ok(Place { url, key: Key::Own(k), is_here: false }) if url == OPENAI && k == "k"));
        assert!(place(Some("http://a.example/v1"), Some("k")).is_err() && place(Some("http://127.0.0.1.a.example"), Some("k")).is_err() && place(Some("file:///c:/x"), None).is_err() && place(Some("https://a@b"), None).is_err());
        let (at, asked) = server();
        let (_b, heard) = begin(&at, Some("sk-secret"));
        let q = asked.recv().unwrap();
        assert!(q.head.contains("Authorization: Bearer sk-secret"));
        q.whole(401, r#"{"error":{"message":"Incorrect API key provided: sk-secret","code":"invalid_api_key"}}"#);
        let told = until(&heard, |e| matches!(e, Event::Gone));
        assert!(matches!(&told[..], [Event::Failed(Why::SignedOut, t), Event::Gone] if !t.contains("secret")), "{told:?}");
        // Nobody is there.
        let from = Instant::now();
        let (_b, heard) = begin("127.0.0.1:9", None);
        let told = until(&heard, |e| matches!(e, Event::Gone));
        assert!(matches!(&told[..], [Event::Failed(Why::Offline, _), Event::Gone]), "{told:?}");
        println!("nobody there: known after {:?}", from.elapsed());
    }
}
