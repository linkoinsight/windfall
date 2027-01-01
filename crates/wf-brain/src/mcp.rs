//! The Model Context Protocol, from the side of whoever has the tools: over stdin and stdout for other apps, and inside of Claude's own line.
//! One JSON object a line. Nothing is ever answered "done" that was not: a tool nobody offered is an error, in words the model understands.
use crate::Part;
use crate::pieces::mcp_parts;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use wf_base::json::Json;
use wf_base::stop::Stop;
use wf_base::{arr, obj};

#[derive(Debug, Clone, Default)]
pub struct Server { pub name: String, pub title: String, pub version: String, /** How to work with it, in a few sentences. */ pub about: String, pub tools: Vec<Offer> }
#[derive(Debug, Clone, Default)]
pub struct Offer { pub name: String, pub about: String, pub schema: Json, /** It only looks. */ pub reads: bool }
#[derive(Debug, Clone)]
pub struct Call { pub id: Json, pub tool: String, pub given: Json, /** What the caller says beside it, such as its own number for the call. */ pub meta: Json }
/// What came of a call. `failed` lets the model know that it did not work; the parts say why.
#[derive(Debug, Clone)]
pub struct Result { pub parts: Vec<Part>, pub failed: bool }
impl Result {
    pub fn text(t: impl Into<String>) -> Result { Result { parts: vec![Part::Text(t.into())], failed: false } }
    pub fn error(t: impl Into<String>) -> Result { Result { parts: vec![Part::Text(t.into())], failed: true } }
}

/// The newest version of the protocol that is spoken here. An older one that is asked for is spoken too: what is used is the same in all.
const NEWEST: &str = "2025-11-25";

pub enum Heard { /** To be sent back as it is. */ Answer(Json), Call(Call), /** The caller no longer wants to know. */ TakenBack(Json), Nothing }

impl Server {
    pub fn hear(&self, q: &Json) -> Heard {
        let (id, method, given) = (q.get("id"), q.get("method").text(), q.get("params"));
        if method.is_empty() { return if id.is_null() || q.has("result") || q.has("error") { Heard::Nothing } else { Heard::Answer(error(id, -32600, "That is no request.")) }; }
        if id.is_null() { return if method == "notifications/cancelled" { Heard::TakenBack(given.get("requestId").clone()) } else { Heard::Nothing }; }
        let is = |r: Json| Heard::Answer(obj! { "jsonrpc": "2.0", "id": id.clone(), "result": r });
        match method {
            "initialize" => is(self.hello(given.get("protocolVersion").str())),
            "ping" => is(Json::map()),
            "tools/list" => is(self.list()),
            "tools/call" => {
                let tool = given.get("name").text();
                if self.tools.iter().any(|t| t.name == tool) { return Heard::Call(Call { id: id.clone(), tool: tool.into(), given: given.get("arguments").clone(), meta: given.get("_meta").clone() }); }
                Heard::Answer(answer(id, &Result::error(self.unknown(tool))))
            }
            m => Heard::Answer(error(id, -32601, &format!("Windfall does not do {}.", wf_base::text::one_line(m, 60)))),
        }
    }
    /// An old instruction somewhere can speak of tools that are no more. Told "done", a model believes it.
    pub fn unknown(&self, tool: &str) -> String {
        format!("There is no tool \"{}\" here, and nothing was done. There is only: {}.", wf_base::text::one_line(tool, 60), self.tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", "))
    }
    pub fn hello(&self, asked: Option<&str>) -> Json {
        obj! { "protocolVersion": asked.filter(|v| v.len() == 10).unwrap_or(NEWEST), "capabilities": obj! { "tools": Json::map() },
            "serverInfo": obj! { "name": &self.name, "title": &self.title, "version": &self.version }, "instructions": &self.about }
    }
    pub fn list(&self) -> Json {
        obj! { "tools": Json::List(self.tools.iter().map(|t| obj! { "name": &t.name, "description": &t.about,
            "inputSchema": if t.schema.is_null() { obj! { "type": "object", "properties": Json::map() } } else { t.schema.clone() },
            "annotations": obj! { "readOnlyHint": t.reads, "destructiveHint": !t.reads },
            // Shown to the model from the start: looked for first, a tool costs a round of its own. And an answer of its full length is not put in a file.
            "_meta": obj! { "anthropic/alwaysLoad": true, "anthropic/maxResultSizeChars": 200_000, "antigravity/alwaysLoad": true } }).collect()) }
    }
}
pub fn answer(id: &Json, r: &Result) -> Json {
    let mut j = obj! { "content": mcp_parts(&r.parts) };
    if r.failed { j.set("isError", true); }
    obj! { "jsonrpc": "2.0", "id": id.clone(), "result": j }
}
pub fn error(id: &Json, code: i64, why: &str) -> Json { obj! { "jsonrpc": "2.0", "id": id.clone(), "error": obj! { "code": code, "message": why } } }

/// Reads requests until there are no more, and has `call` do what is asked, each on a thread of its own: a question to the person must not hold
/// up everything else. The [`Stop`] is set when the caller takes it back or is gone. While a call goes on, a sign of life is sent every ten
/// seconds to a caller that asked for them, since some give up on what is silent.
pub fn serve(from: impl BufRead, to: impl Write + Send + 'static, server: &Server, call: Arc<dyn Fn(Call, Stop) -> Result + Send + Sync>) {
    let to = Arc::new(Mutex::new(to));
    let say = |to: &Mutex<_>, j: &Json| { let mut to: std::sync::MutexGuard<'_, _> = to.lock().unwrap_or_else(|e| e.into_inner()); write_line(&mut *to, j) };
    let going: Arc<Mutex<Vec<(Json, Stop)>>> = Arc::default();
    fn write_line(to: &mut impl Write, j: &Json) { let mut l = j.to_string(); l.push('\n'); let _ = to.write_all(l.as_bytes()).and_then(|()| to.flush()); }
    crate::child::lines(from, crate::child::LONGEST, &mut |l| {
        let Some(l) = l else { return };
        let text = String::from_utf8_lossy(l);
        if text.trim().is_empty() { return; }
        let Ok(j) = Json::parse(&text) else { say(&to, &error(&Json::Null, -32700, "That is no JSON.")); return };
        // Several in one, as older versions of the protocol had it.
        let all = if let Json::List(l) = j { l } else { vec![j] };
        for q in all {
            match server.hear(&q) {
                Heard::Answer(a) => say(&to, &a),
                Heard::Nothing => {}
                Heard::TakenBack(id) => if let Ok(g) = going.lock() { for (_, s) in g.iter().filter(|(i, _)| *i == id) { s.set(); } },
                Heard::Call(c) => {
                    let (stop, id, asked) = (Stop::new(), c.id.clone(), c.meta.get("progressToken").clone());
                    if let Ok(mut g) = going.lock() { g.push((id.clone(), stop.clone())); }
                    let (mine, does, over) = (going.clone(), call.clone(), Stop::new());
                    let (to_alive, over_alive) = (to.clone(), over.clone());
                    if !asked.is_null() {
                        let _ = std::thread::Builder::new().name("mcp-alive".into()).stack_size(64 << 10).spawn(move || {
                            let mut n = 0;
                            while over_alive.rest(std::time::Duration::from_secs(10)) { n += 1; let j = obj! { "jsonrpc": "2.0", "method": "notifications/progress", "params": obj! { "progressToken": asked.clone(), "progress": n } }; if let Ok(mut t) = to_alive.lock() { write_line(&mut *t, &j); } }
                        });
                    }
                    let to_done = to.clone();
                    let (id2, over2) = (id.clone(), over.clone());
                    let made = std::thread::Builder::new().name("mcp-call".into()).stack_size(512 << 10).spawn(move || {
                        let r = does(c, stop.clone());
                        over.set();
                        if let Ok(mut g) = mine.lock() { g.retain(|(i, _)| *i != id); }
                        // Whoever took it back wants no answer.
                        if !stop.is_set() && let Ok(mut t) = to_done.lock() { write_line(&mut *t, &answer(&id, &r)); }
                    });
                    if made.is_err() { over2.set(); say(&to, &answer(&id2, &Result::error("The computer has no room for it now. Nothing was done."))); }
                }
            }
        }
    });
    if let Ok(g) = going.lock() { for (_, s) in g.iter() { s.set(); } }
}

/// Stands among the surroundings of every assistant that Windfall itself has started. A Windfall that is started as a tool and finds it is a
/// second pair of hands of the same assistant: it should offer nothing then. See [`is_in_hand`].
pub const IN_HAND: &str = "WINDFALL_IN_HAND";
pub fn is_in_hand() -> bool { std::env::var_os(IN_HAND).is_some_and(|v| !v.is_empty()) }

/// A name that is new for each version: some assistants keep what an older one told them of its tools under the name, and go on asking for those.
pub const SERVER: &str = concat!("windfall-", env!("CARGO_PKG_VERSION_MAJOR"), "-", env!("CARGO_PKG_VERSION_MINOR"), "-", env!("CARGO_PKG_VERSION_PATCH"));
/// The server that has the one tool of a talk.
pub(crate) fn of_tool(t: &crate::Tool) -> Server {
    let schema = if t.schema.is_null() { obj! { "type": "object", "properties": Json::map().with(&t.script, obj! { "type": "string" }), "required": arr![&t.script], "additionalProperties": false } } else { t.schema.clone() };
    Server { name: SERVER.into(), title: "Windfall".into(), version: env!("CARGO_PKG_VERSION").into(), about: String::new(), tools: vec![Offer { name: t.name.clone(), about: t.about.clone(), schema, reads: false }] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    fn server() -> Server { of_tool(&crate::Tool { name: "windfall".into(), about: "Does it.".into(), schema: Json::Null, script: "script".into() }) }
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl Write for Kept { fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.lock().unwrap().extend_from_slice(b); Ok(b.len()) } fn flush(&mut self) -> std::io::Result<()> { Ok(()) } }
    impl Kept { fn lines(&self) -> Vec<Json> { String::from_utf8(self.0.lock().unwrap().clone()).unwrap().lines().map(|l| Json::parse(l).unwrap()).collect() } }

    #[test]
    fn a_whole_talk_with_an_app() {
        let said = concat!(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#, "\n", r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, "\nrubbish\n\n",
            r#"{"jsonrpc":"2.0","id":"a","method":"tools/list"}"#, "\n", r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"windfall","arguments":{"script":"open(1)"}}}"#, "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"desktop_act_batch","arguments":{}}}"#, "\n", r#"{"jsonrpc":"2.0","id":4,"method":"resources/list"}"#, "\n", r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#);
        // The calls are done beside the reading, so the end must not come before they are over.
        struct Slow<'a>(&'a [u8]);
        impl std::io::Read for Slow<'_> { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { if self.0.is_empty() { std::thread::sleep(Duration::from_millis(100)); return Ok(0); } let n = self.0.len().min(b.len()); b[..n].copy_from_slice(&self.0[..n]); self.0 = &self.0[n..]; Ok(n) } }
        let kept = Kept::default();
        serve(std::io::BufReader::new(Slow(said.as_bytes())), kept.clone(), &server(), Arc::new(|c, _| Result::text(format!("did {}", c.given.get("script").text()))));
        let all = kept.lines();
        let of = |id: Json| all.iter().find(|j| *j.get("id") == id).cloned().unwrap_or_default();
        assert_eq!((of(0.into()).at("result.protocolVersion").text(), of(0.into()).at("result.serverInfo.name").text()), ("2025-06-18", SERVER));
        assert_eq!(of("a".into()).at("result.tools.0.inputSchema.required.0").text(), "script");
        assert_eq!((of(2.into()).at("result.content.0.text").text(), of(2.into()).at("result.isError").is_null()), ("did open(1)", true));
        assert!(of(3.into()).at("result.isError").is_true() && of(3.into()).at("result.content.0.text").text().contains("nothing was done"));
        assert_eq!((of(4.into()).at("error.code").int(), of(5.into()).get("result").to_string()), (Some(-32601), "{}".into()));
        assert_eq!(all.iter().filter(|j| j.at("error.code").int() == Some(-32700)).count(), 1);
    }
    #[test]
    fn what_is_taken_back_stops_and_is_not_answered() {
        let (r, mut w) = std::io::pipe().unwrap();
        let kept = Kept::default();
        let (k, t) = (kept.clone(), Instant::now());
        let served = std::thread::spawn(move || serve(std::io::BufReader::new(r), k, &server(), Arc::new(|c, s| { s.rest(Duration::from_secs(20)); Result::text(format!("over {}", c.id)) })));
        for l in [r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"windfall","arguments":{}}}"#, r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#, r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#] { writeln!(w, "{l}").unwrap(); }
        std::thread::sleep(Duration::from_millis(150));
        drop(w);
        served.join().unwrap();
        assert!(t.elapsed() < Duration::from_secs(3));
        assert_eq!(kept.lines().iter().map(|j| j.get("id").clone()).collect::<Vec<_>>(), vec![Json::Int(2)]);
    }
}
