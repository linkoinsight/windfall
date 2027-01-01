//! `--mcp`: a program that speaks MCP over its standard input on one side, Windfall's pipe on the other. It knows both ways MCP is spoken: with a
//! greeting first (up to 2025-11-25), and without one, where every request says for itself which version it is in (2026-07-28).
use crate::pipe::{self, Out, raw};
use crate::who::Running;
use crate::{KEY, note, old};
use std::io::{Read, Write};
use std::os::windows::io::OwnedHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::{child, obj, text};

const NEW: &str = "2026-07-28";
/// Those with a greeting, the newest first.
const GREETED: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// So much of an answer is taken whole; the rest a client would put away in a file.
const LONG_ANSWER: i64 = 200_000;
const BEAT: Duration = Duration::from_secs(3);
/// A computer that has just been turned on, or one that looks at a new program first, takes its time.
const START: Duration = Duration::from_secs(30);
/// One that has just gone may be on its way back, as after an update.
const AGAIN: Duration = Duration::from_secs(1);

struct Waits { n: u64, id: Json, token: Json, is_new: bool, beats: u32 }
struct Mcp { tool: String, about: String, program: PathBuf, key: Option<String>, /** To the client. */ say: Out, calls: Mutex<Vec<Waits>>, /** To Windfall. */ out: Out, next: AtomicU64, beats: AtomicBool }

pub fn mcp_main(program: &Path, tool: &str, about: &str) -> i32 {
    let key = std::env::var(KEY).ok().filter(|k| !k.is_empty());
    // Whatever is started from here has no business with it.
    // SAFETY: on Windows this may be done whatever other threads do, says its documentation; and nothing else runs yet.
    unsafe { std::env::remove_var(KEY) };
    serve(std::io::stdin().lock(), Box::new(std::io::stdout()), program, tool, about, key)
}

/// Until `from` ends: then the client is gone, and all of it is over.
pub fn serve(from: impl Read, mut to: Box<dyn Write + Send>, program: &Path, tool: &str, about: &str, key: Option<String>) -> i32 {
    let (Ok(say), Ok(out)) = (Out::new(), Out::new()) else { return 1 };
    let me = Arc::new(Mcp { tool: tool.into(), about: about.into(), program: program.into(), key, say, calls: Mutex::default(), out, next: AtomicU64::new(1), beats: AtomicBool::new(false) });
    // A client that does not read holds up this thread and nothing else. One that cannot be told anything any more has gone.
    let its = me.clone();
    let written = std::thread::Builder::new().name("out".into()).spawn(move || loop {
        let l = its.say.next();
        if !l.is_empty() { if to.write_all(&l).and_then(|_| to.flush()).is_err() { its.say.end(); its.out.end(); return; } } else if its.say.is_over() { return; } else { its.say.wait(); }
    });
    let its = me.clone();
    let reached = std::thread::Builder::new().name("pipe".into()).spawn(move || its.pipe());
    let (Ok(written), Ok(_)) = (written, reached) else { return 1 };
    child::lines(from, child::LONGEST, &mut |l| me.line(l));
    // What is asked for still goes on there: the pipe ends, and with it the calls.
    me.calls().clear();
    me.out.end();
    // What has been answered already still goes out.
    me.say.end();
    let end = Instant::now();
    while !written.is_finished() && end.elapsed() < Duration::from_millis(300) { std::thread::sleep(Duration::from_millis(2)); }
    0
}

impl Mcp {
    fn calls(&self) -> MutexGuard<'_, Vec<Waits>> { self.calls.lock().unwrap_or_else(|e| e.into_inner()) }
    fn send(&self, j: Json) { self.say.put(0, j.with("jsonrpc", "2.0").to_string()); }
    fn error(&self, id: Option<&Json>, code: i64, why: &str, data: Option<Json>) {
        let e = obj! { "code": code, "message": why }.with_some("data", data);
        self.send(Json::map().with_some("id", id.cloned()).with("error", e));
    }
    fn result(&self, id: &Json, is_new: bool, mut r: Json) {
        if is_new { r.set("resultType", "complete"); r.set("_meta", obj! { "io.modelcontextprotocol/serverInfo": me() }); }
        self.send(obj! { "id": id.clone(), "result": r });
    }

    fn line(self: &Arc<Self>, l: Option<&[u8]>) {
        let Some(l) = l else { return self.error(None, -32600, "a message may have 32 MB at most", None) };
        let l = String::from_utf8_lossy(l);
        let l = l.trim_start_matches('\u{feff}').trim();
        if l.is_empty() { return; }
        match Json::parse(l) {
            // Several at once, as 2025-03-26 had it: each is answered by itself.
            Ok(Json::List(all)) if !all.is_empty() => for j in all { self.message(&j); },
            Ok(j) => self.message(&j),
            Err(e) => self.error(None, -32700, &format!("this is no JSON: {e}"), None),
        }
    }

    fn message(self: &Arc<Self>, j: &Json) {
        let (id, params) = (j.get("id"), j.get("params"));
        let Some(method) = j.get("method").str() else {
            // An answer to something we never ask.
            if j.has("result") || j.has("error") { return; }
            return self.error(None, -32600, "a message needs a \"method\"", None);
        };
        if id.is_null() { if method == "notifications/cancelled" { self.cancel(params.get("requestId")); } return; }
        if !matches!(id, Json::Str(_) | Json::Int(_) | Json::Num(_)) { return self.error(None, -32600, "an id is a text or a number", None); }
        let meta = params.get("_meta");
        let version = meta.get("io.modelcontextprotocol/protocolVersion");
        let is_new = !version.is_null() || method == "server/discover" || method == "subscriptions/listen";
        if is_new && version.str() != Some(NEW) {
            // One that greets says its version there. Anything with one of those here means it too.
            let Some(v) = version.str() else { return self.error(Some(id), -32602, "_meta needs \"io.modelcontextprotocol/protocolVersion\"", None) };
            if !GREETED.contains(&v) || method == "server/discover" { return self.error(Some(id), -32022, "Unsupported protocol version", Some(obj! { "supported": vec![Json::from(NEW)], "requested": v })); }
        }
        let is_new = version.str() == Some(NEW);
        if is_new && !matches!(meta.get("io.modelcontextprotocol/clientCapabilities"), Json::Map(_)) { return self.error(Some(id), -32602, "_meta needs \"io.modelcontextprotocol/clientCapabilities\"", None); }
        let for_long = |r: Json| if is_new { r.with("ttlMs", 3_600_000).with("cacheScope", "public") } else { r };
        match method {
            "initialize" => {
                let asked = params.get("protocolVersion").text();
                let version = GREETED.iter().find(|v| **v == asked).unwrap_or(&GREETED[0]);
                self.result(id, false, obj! { "protocolVersion": *version, "capabilities": obj! { "tools": Json::map() }, "serverInfo": me() });
                self.reach();
            }
            "server/discover" => { self.result(id, true, for_long(obj! { "supportedVersions": vec![Json::from(NEW)], "capabilities": obj! { "tools": Json::map() } })); self.reach(); }
            "ping" => self.result(id, is_new, Json::map()),
            "tools/list" => { self.result(id, is_new, for_long(obj! { "tools": vec![self.tool()] })); self.reach(); }
            "tools/call" => self.call(id, params, is_new),
            // Nothing here ever changes by itself. It stands open until it is taken back, as it should.
            "subscriptions/listen" => self.send(obj! { "method": "notifications/subscriptions/acknowledged", "params": obj! { "_meta": obj! { "io.modelcontextprotocol/subscriptionId": id.clone() }, "notifications": Json::map() } }),
            _ => self.error(Some(id), -32601, &format!("there is no \"{}\" here", text::one_line(method, 80)), None),
        }
    }

    fn tool(&self) -> Json {
        obj! {
            "name": self.tool.as_str(), "title": "Windfall", "description": self.about.as_str(),
            "inputSchema": obj! { "type": "object", "properties": obj! { "script": obj! { "type": "string", "description": "The script to run" } }, "required": vec![Json::from("script")] },
            "annotations": obj! { "title": "Windfall", "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true },
            "_meta": obj! { "anthropic/alwaysLoad": true, "anthropic/maxResultSizeChars": LONG_ANSWER }
        }
    }

    fn call(self: &Arc<Self>, id: &Json, params: &Json, is_new: bool) {
        let (name, args) = (params.get("name").text(), params.get("arguments"));
        // A model that calls its one value something else means the same.
        let script = args.get("script").str().or(match args.entries() { [(_, Json::Str(s))] => Some(s), _ => None });
        let method = match script {
            _ if name != self.tool && name.starts_with("desktop_") => match old(name, args) {
                Ok(crate::Asked::Script(s)) => Ok(("script", obj! { "script": s })),
                Ok(crate::Asked::Memory) => Ok(("memory", Json::map())),
                Ok(crate::Asked::Ping) => Ok(("ping", Json::map())),
                Err(why) => Err(why),
            },
            _ if name != self.tool => return self.error(Some(id), -32602, &format!("Unknown tool: {}. There is one: {}", text::one_line(name, 80), self.tool), None),
            Some(s) if !s.trim().is_empty() => Ok(("script", obj! { "script": s })),
            _ => Err("nothing was done: put what is to be done in \"script\"".into()),
        };
        let (method, params_) = match method { Ok(m) => m, Err(why) => return self.result(id, is_new, failed(&why)) };
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let token = params.at("_meta").get("progressToken").clone();
        let beats = !token.is_null();
        {
            // Both or neither: what is not on its way has gone out.
            let mut all = self.calls();
            all.push(Waits { n, id: id.clone(), token, is_new, beats: 0 });
            self.out.put(n, obj! { "id": n, "method": method, "params": params_ }.to_string());
        }
        self.reach();
        if beats && !self.beats.swap(true, Ordering::SeqCst) {
            let me = Arc::downgrade(self);
            let _ = std::thread::Builder::new().name("beat".into()).spawn(move || loop { std::thread::sleep(BEAT); let Some(me) = me.upgrade() else { return }; me.beat(); });
        }
    }
    /// It is alive, and it still works on it. A client that waits for a fixed time begins to count anew.
    fn beat(&self) {
        for w in self.calls().iter_mut().filter(|w| !w.token.is_null()) {
            w.beats += 1;
            self.send(obj! { "method": "notifications/progress", "params": obj! { "progressToken": w.token.clone(), "progress": w.beats, "message": "Windfall is working on it" } });
        }
    }
    fn cancel(&self, id: &Json) {
        let mut all = self.calls();
        let Some(i) = all.iter().position(|w| w.id == *id) else { return };
        let w = all.remove(i);
        drop(all);
        if !self.out.take_back(w.n) { self.out.put(0, obj! { "method": "cancel", "params": obj! { "id": w.n } }.to_string()); }
    }
    /// Somebody may want something soon: when Windfall runs, it is looked up already, and there it is found out who asks.
    fn reach(&self) { self.out.wake(); }

    fn answered(&self, n: u64, r: impl FnOnce() -> Json) {
        let w = { let mut all = self.calls(); let Some(i) = all.iter().position(|w| w.n == n) else { return }; all.remove(i) };
        self.result(&w.id, w.is_new, r());
    }
    /// All that has gone out and not come back, or all there is.
    fn fail(&self, all: bool, why: &str) {
        let those: Vec<u64> = self.calls().iter().filter(|w| all || !self.out.has(w.n)).map(|w| w.n).collect();
        for n in those { self.out.take_back(n); self.answered(n, || failed(why)); }
    }

    /// The thread that keeps the connection.
    fn pipe(&self) {
        let mut lost = None::<Instant>;
        loop {
            self.out.wait();
            if self.out.is_over() { return; }
            let has_calls = || !self.calls().is_empty();
            let h = match self.connect() {
                Ok(Some(h)) => h,
                Err(why) => { note(&why); if has_calls() { self.fail(true, &why); } continue; }
                Ok(None) if !has_calls() => continue,
                Ok(None) => match self.start(lost) { Ok(h) => h, Err(why) => { note(&why); self.fail(true, &why); continue; } },
            };
            let hello = obj! { "id": 0, "method": "hello", "params": obj! { "version": env!("CARGO_PKG_VERSION") }.with_some("key", self.key.as_deref()) };
            pipe::talk(raw(&h), &self.out, format!("{hello}\n"), &mut |l| { if let Some(j) = l.and_then(|l| Json::parse(&String::from_utf8_lossy(l)).ok()) { self.heard(j); } true });
            drop(h);
            lost = Some(Instant::now());
            if self.out.is_over() { return; }
            // It is not sent again: nobody knows how far it came.
            self.fail(false, "Windfall ended while it worked on this. Look what is there before you do any of it again.");
            // What was asked for after that still waits, and for those a new connection is made.
            if has_calls() { self.reach(); }
        }
    }
    fn heard(&self, j: Json) {
        let Some(n) = j.get("id").int() else { return };
        if n <= 0 { if n == 0 && self.key.is_some() && !j.at("result.ours").is_true() { note("Windfall did not take our key"); } return; }
        self.answered(n as u64, || match j.get("error").str() { Some(why) => failed(why), None => content(j.get("result")) });
    }

    /// None when nobody is there. An error when somebody else is.
    fn connect(&self) -> Result<Option<OwnedHandle>, String> {
        let mut none = Ok(None);
        for name in pipe::names() {
            let h = match pipe::call(&name, Duration::from_secs(2)) {
                Ok(h) => h,
                // It is there, and this program may not come to it: to start another one would help nobody.
                Err(e) if e.code() == windows::Win32::Foundation::ERROR_ACCESS_DENIED.to_hresult() => { none = Err("Windows does not let this app reach Windfall, probably because the app keeps what it starts shut in (a sandbox). Tell the person that Windfall cannot be used from here until that is switched off for it.".into()); continue; }
                Err(_) => continue,
            };
            let Some(there) = Running::holds(raw(&h)) else { none = Err("whoever holds Windfall's pipe cannot be looked at".into()); continue };
            if there.is_program(&self.program) { return Ok(Some(h)); }
            none = Err(format!("another program ({}) stands where Windfall should be, and was told nothing. Ask the person to end it and to start Windfall.", there.file.file_name().unwrap_or_default().to_string_lossy()));
        }
        none
    }
    fn start(&self, lost: Option<Instant>) -> Result<OwnedHandle, String> {
        let end = Instant::now() + START;
        let mut begun = lost.is_some_and(|l| l.elapsed() < AGAIN).then(Instant::now);
        let mut is_started = false;
        while Instant::now() < end {
            if !is_started && begun.is_none_or(|b| b.elapsed() > AGAIN) { is_started = true; crate::start::quietly(&self.program)?; }
            begun = begun.or(Some(Instant::now()));
            if self.out.is_over() { return Err("over".into()); }
            if let Some(h) = self.connect()? { return Ok(h); }
            std::thread::sleep(Duration::from_millis(30));
        }
        Err("Windfall was started and does not answer yet. Try once more in a moment; when it still does not, ask the person to open Windfall from the Start menu.".into())
    }
}

fn me() -> Json { obj! { "name": "windfall", "title": "Windfall", "version": env!("CARGO_PKG_VERSION") } }
fn failed(why: &str) -> Json { obj! { "content": vec![obj! { "type": "text", "text": why }], "isError": true } }
fn content(r: &Json) -> Json {
    let mut all: Vec<Json> = r.get("parts").list().iter().map(|p| match p.get("text").str() { Some(t) => obj! { "type": "text", "text": t }, None => obj! { "type": "image", "data": p.get("picture").clone(), "mimeType": p.get("type").clone() } }).collect();
    if let Some(t) = r.get("text").str() { all.push(obj! { "type": "text", "text": t }); }
    if r.get("last").is_true() { all.push(obj! { "type": "text", "text": "That was all, and the person has been told: say nothing more." }); }
    if all.is_empty() { all.push(obj! { "type": "text", "text": if r.has("status") { "Windfall is there" } else { "done" } }); }
    obj! { "content": all, "isError": false }
}

#[cfg(test)]
pub fn ask_once(script: &str) -> String { tests::ask_once(script) }
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{alone, apart, app, next};
    use crate::{Asked, Part};
    use std::io;
    use std::sync::mpsc;

    /// A client, and what stands between it and Windfall on a thread.
    struct Client { to: Option<mpsc::Sender<Vec<u8>>>, from: mpsc::Receiver<Json>, runs: std::thread::JoinHandle<i32> }
    struct Feed(mpsc::Receiver<Vec<u8>>, Vec<u8>);
    impl Read for Feed { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { if self.1.is_empty() { match self.0.recv() { Ok(v) => self.1 = v, Err(_) => return Ok(0) } } let n = b.len().min(self.1.len()); b[..n].copy_from_slice(&self.1[..n]); self.1.drain(..n); Ok(n) } }
    struct Sink(mpsc::Sender<Json>, Vec<u8>);
    impl Write for Sink {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.1.extend_from_slice(b); while let Some(i) = self.1.iter().position(|&c| c == b'\n') { let l: Vec<u8> = self.1.drain(..=i).collect(); let j = Json::parse(std::str::from_utf8(&l).unwrap().trim_end()).unwrap(); assert_eq!(j.get("jsonrpc").text(), "2.0"); let _ = self.0.send(j); } Ok(b.len()) }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }
    impl Client {
        fn of(program: &Path) -> Client {
            apart();
            let ((to, feed), (sink, from)) = (mpsc::channel(), mpsc::channel());
            let program = program.to_path_buf();
            Client { to: Some(to), from, runs: std::thread::spawn(move || serve(Feed(feed, Vec::new()), Box::new(Sink(sink, Vec::new())), &program, "windfall", "Works this PC", None)) }
        }
        fn new() -> Client { Client::of(&std::env::current_exe().unwrap()) }
        fn say(&self, s: &str) { self.to.as_ref().unwrap().send(format!("{s}\n").into_bytes()).unwrap(); }
        fn hear(&self) -> Json { self.from.recv_timeout(Duration::from_secs(20)).expect("no answer") }
        fn ask(&self, s: &str) -> Json { self.say(s); self.hear() }
        fn silent(&self) { assert!(self.from.recv_timeout(Duration::from_millis(150)).is_err()); }
        fn call(&self, id: i64, script: &str) { self.say(&obj! { "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": obj! { "name": "windfall", "arguments": obj! { "script": script }, "_meta": obj! { "progressToken": id } } }.to_string()); }
        fn ends(mut self) { self.to = None; assert_eq!(self.runs.join().unwrap(), 0); }
    }
    pub fn ask_once(script: &str) -> String { let c = Client::new(); c.call(1, script); let a = c.hear().at("result.content.0.text").text().into(); c.ends(); a }
    const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

    #[test]
    fn it_answers_for_itself_when_windfall_is_not_there() {
        let _one = alone();
        let c = Client::of(Path::new("C:\\not\\there\\windfall.exe"));
        let t = Instant::now();
        // As it was up to 2025-11-25.
        for v in ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"] { assert_eq!(c.ask(&format!(r#"{{"jsonrpc":"2.0","id":0,"method":"initialize","params":{{"protocolVersion":"{v}","capabilities":{{}},"clientInfo":{{"name":"x","version":"1"}}}}}}"#)).at("result.protocolVersion").text(), v); }
        let a = c.ask(r#"{"jsonrpc":"2.0","id":"i","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#);
        assert_eq!((a.get("id").text(), a.at("result.protocolVersion").text(), a.at("result.serverInfo.name").text(), a.at("result.capabilities").has("tools")), ("i", "2025-11-25", "windfall", true));
        c.say(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        let a = c.ask(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
        assert_eq!((a.at("result.tools").list().len(), a.at("result.tools.0.name").text(), a.at("result.tools.0.description").text(), a.at("result.tools.0.inputSchema.required.0").text()), (1, "windfall", "Works this PC", "script"));
        assert!(!a.get("result").has("resultType") && !a.get("result").has("ttlMs"));
        assert_eq!(c.ask(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#).to_string(), r#"{"id":2,"result":{},"jsonrpc":"2.0"}"#);
        // As it is from 2026-07-28 on.
        let a = c.ask(&format!(r#"{{"jsonrpc":"2.0","id":3,"method":"server/discover","params":{{{META}}}}}"#));
        assert_eq!((a.at("result.resultType").text(), a.at("result.supportedVersions.0").text(), a.at("result.cacheScope").text()), ("complete", "2026-07-28", "public"));
        assert!(a.at("result.ttlMs").int().is_some_and(|t| t > 0) && a.at("result._meta").get("io.modelcontextprotocol/serverInfo").get("name").text() == "windfall");
        let a = c.ask(&format!(r#"{{"jsonrpc":"2.0","id":4,"method":"tools/list","params":{{{META}}}}}"#));
        assert_eq!((a.at("result.resultType").text(), a.at("result.tools.0.name").text(), a.at("result.ttlMs").int().is_some()), ("complete", "windfall", true));
        let a = c.ask(&format!(r#"{{"jsonrpc":"2.0","id":"s","method":"subscriptions/listen","params":{{{META},"notifications":{{"toolsListChanged":true}}}}}}"#));
        assert_eq!((a.get("method").text(), a.at("params._meta").get("io.modelcontextprotocol/subscriptionId").text(), a.at("params.notifications").to_string()), ("notifications/subscriptions/acknowledged", "s", "{}".into()));
        for (ask, code) in [
            (r#"{"jsonrpc":"2.0","id":5,"method":"server/discover"}"#, -32602),
            (r#"{"jsonrpc":"2.0","id":5,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#, -32602),
            (r#"{"jsonrpc":"2.0","id":5,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2031-01-01","io.modelcontextprotocol/clientCapabilities":{}}}}"#, -32022),
            (r#"{"jsonrpc":"2.0","id":5,"method":"resources/list"}"#, -32601),
            (r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"other","arguments":{}}}"#, -32602),
        ] { let a = c.ask(ask); assert_eq!((a.get("id").int(), a.at("error.code").int()), (Some(5), Some(code)), "{ask}"); }
        // Rubbish: said, and it goes on.
        for (ask, code) in [("GET / HTTP/1.1", -32700), ("{\"id\":", -32700), ("7", -32600), ("{}", -32600), (r#"{"jsonrpc":"2.0","id":[1],"method":"ping"}"#, -32600), ("\u{0}\u{1}", -32700)] { let a = c.ask(ask); assert_eq!((a.has("id"), a.at("error.code").int()), (false, Some(code)), "{ask}"); }
        c.to.as_ref().unwrap().send(b"\xff\xfe{\"a\n".to_vec()).unwrap();
        assert_eq!(c.hear().at("error.code").int(), Some(-32700));
        // Nothing is said to what asks for no answer.
        for s in ["", "   ", "[]x".get(..0).unwrap(), r#"{"jsonrpc":"2.0","method":"notifications/what"}"#, r#"{"jsonrpc":"2.0","id":9,"result":{}}"#, r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":77}}"#] { c.say(s); }
        c.silent();
        c.say(r#"[{"jsonrpc":"2.0","id":10,"method":"ping"},{"jsonrpc":"2.0","id":11,"method":"ping"}]"#);
        assert_eq!((c.hear().get("id").int(), c.hear().get("id").int()), (Some(10), Some(11)));
        eprintln!("all that, one after the other, in {:?}", t.elapsed());
        // Only what needs Windfall says that it is not there.
        c.call(12, "look();");
        let a = c.hear();
        assert!(a.at("result.isError").is_true() && a.at("result.content.0.text").text().contains("install it again"), "{a}");
        // An old tool that has gone needs nobody to say so.
        let a = c.ask(r#"{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"desktop_macro_run","arguments":{"name":"x"}}}"#);
        assert!(a.at("result.isError").is_true() && a.at("result.content.0.text").text().contains("routines"));
        assert!(c.ask(r#"{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"windfall"}}"#).at("result.content.0.text").text().contains("nothing was done"));
        c.ends();
    }

    #[test]
    fn a_call_goes_through_and_can_be_followed_and_taken_back() {
        let _one = alone();
        let (door, asked) = app();
        let c = Client::new();
        c.call(1, "look();");
        let call = next(&asked);
        assert_eq!(call.what, Asked::Script("look();".into()));
        call.answer.give(Ok(vec![Part::Text("one".into()), Part::Picture(b"\x89PNGx".to_vec())]), true);
        assert_eq!(c.hear().get("result").to_string(), r#"{"content":[{"type":"text","text":"one"},{"type":"image","data":"iVBOR3g=","mimeType":"image/png"},{"type":"text","text":"That was all, and the person has been told: say nothing more."}],"isError":false}"#);
        c.call(2, "no");
        next(&asked).answer.give(Err("line 1: no".into()), false);
        assert_eq!(c.hear().get("result").to_string(), r#"{"content":[{"type":"text","text":"line 1: no"}],"isError":true}"#);
        // It means the same under another name, and in the other way of speaking.
        let a = |c: &Client| c.say(&format!(r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"windfall","arguments":{{"code":"look();"}},{META}}}}}"#));
        a(&c);
        next(&asked).answer.give(Ok(Vec::new()), false);
        let r = c.hear();
        assert_eq!((r.at("result.resultType").text(), r.at("result.content.0.text").text()), ("complete", "done"));
        c.say(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"desktop_inspect","arguments":{}}}"#);
        assert!(matches!(next(&asked).what, Asked::Script(s) if s.contains("look(w")));
        assert!(c.hear().at("result.content.0.text").text().contains("nothing came of it"));
        // Taken back: it stops there, and nothing more is said of it. The other one goes on.
        c.call(5, "long work");
        let five = next(&asked);
        c.call(6, "more work");
        let six = next(&asked);
        let t = Instant::now();
        c.say(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":5,"reason":"enough"}}"#);
        assert!(!five.stop.rest(Duration::from_secs(2)) && !six.stop.is_set());
        eprintln!("taken back in {:?}", t.elapsed());
        five.answer.give(Ok(vec![Part::Text("too late".into())]), false);
        // Told of while it lasts, each time a higher number, and not after it is over.
        for n in 1..3 { let p = c.hear(); assert_eq!((p.get("method").text(), p.at("params.progressToken").int(), p.at("params.progress").int()), ("notifications/progress", Some(6), Some(n))); }
        six.answer.give(Ok(vec![Part::Text("at last".into())]), false);
        assert_eq!(c.hear().at("result.content.0.text").text(), "at last");
        std::thread::sleep(BEAT + Duration::from_millis(100));
        c.silent();
        // Thirty-two megabytes in one message, and one that is too long.
        let long = "x".repeat((32 << 20) - 1000);
        c.call(7, &long);
        assert_eq!(c.hear().at("result.content.0.text").text(), long.len().to_string());
        c.call(8, &(long + &"x".repeat(2000)));
        assert_eq!(c.hear().at("error.code").int(), Some(-32600));
        c.call(9, "quick");
        assert_eq!(c.hear().at("result.content.0.text").text(), "quick");
        // It goes in the middle: what it had asked for is stopped.
        c.call(10, "work");
        let ten = next(&asked);
        let t = Instant::now();
        c.ends();
        assert!(!ten.stop.rest(Duration::from_secs(2)));
        eprintln!("the client went, and the call was stopped {:?} later", t.elapsed());
        drop(door);
    }

    #[test]
    fn windfall_ends_and_comes_back() {
        let _one = alone();
        let (door, asked) = app();
        let c = Client::new();
        c.call(1, "work");
        let call = next(&asked);
        drop(door);
        let a = c.hear();
        assert!(a.at("result.isError").is_true() && a.at("result.content.0.text").text().contains("ended while it worked"), "{a}");
        drop(call);
        // Asked for while nobody is there, and answered by the next one.
        c.call(2, "quick");
        std::thread::sleep(Duration::from_millis(200));
        let (_door, _asked) = app();
        assert_eq!(c.hear().at("result.content.0.text").text(), "quick");
        c.ends();
    }

    #[test]
    fn one_that_stands_in_windfalls_place_is_told_nothing() {
        let _one = alone();
        let (_door, asked) = app();
        // The pipe is held by this very program, and it is another that is expected there.
        let c = Client::of(Path::new("C:\\Windows\\System32\\cmd.exe"));
        c.call(1, "quick");
        let a = c.hear();
        assert!(a.at("result.isError").is_true() && a.at("result.content.0.text").text().contains("another program"), "{a}");
        assert!(asked.try_recv().is_err());
        c.ends();
    }
}
