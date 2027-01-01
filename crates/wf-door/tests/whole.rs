//! The whole way, with programs of their own at each end: a client, `door.exe --mcp`, and the example app behind it.
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wf_base::json::Json;

struct Place { home: PathBuf, trial: String }
impl Place {
    fn new(name: &str) -> Place { let home = std::env::temp_dir().join(format!("wf-door-whole-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&home); std::fs::create_dir_all(&home).unwrap(); Place { home, trial: format!("whole{name}{}", std::process::id()) } }
    fn start(&self, args: &[&str]) -> Child {
        let me = std::env::current_exe().unwrap();
        let door = me.ancestors().map(|a| a.join("examples\\door.exe")).find(|p| p.is_file()).expect("cargo builds the examples with the tests");
        Command::new(door).args(args).env("WINDFALL_HOME", &self.home).env("WINDFALL_TRIAL", &self.trial).creation_flags(0x0800_0000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap()
    }
    fn asked(&self) -> Vec<Json> { std::fs::read_to_string(self.home.join("asked.txt")).unwrap_or_default().lines().filter_map(|l| Json::parse(l).ok()).collect() }
    fn until(&self, what: &str, is: impl Fn(&Json) -> bool) -> Json { let t = Instant::now(); loop { if let Some(j) = self.asked().into_iter().find(|j| is(j)) { return j; } assert!(t.elapsed() < Duration::from_secs(60), "never came: {what}"); std::thread::sleep(Duration::from_millis(20)); } }
}
impl Drop for Place { fn drop(&mut self) { for j in self.asked() { if let Some(p) = j.get("pid").int() { let _ = Command::new("taskkill").args(["/f", "/pid", &p.to_string(), "/fi", "imagename eq door.exe"]).creation_flags(0x0800_0000).stdout(Stdio::null()).stderr(Stdio::null()).status(); } } let _ = std::fs::remove_dir_all(&self.home); } }

struct Client { child: Child, from: BufReader<std::process::ChildStdout> }
impl Client {
    fn new(p: &Place) -> Client { let mut child = p.start(&["--mcp"]); let from = BufReader::new(child.stdout.take().unwrap()); Client { child, from } }
    fn say(&mut self, s: &str) { let to = self.child.stdin.as_mut().unwrap(); to.write_all(s.as_bytes()).unwrap(); to.write_all(b"\n").unwrap(); }
    fn hear(&mut self) -> Json { let mut l = String::new(); self.from.read_line(&mut l).unwrap(); Json::parse(l.trim_end()).unwrap() }
    fn call(&mut self, id: i64, script: &str) { self.say(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"windfall","arguments":{{"script":"{script}"}}}}}}"#)); }
}

#[test]
fn windfall_is_started_when_somebody_asks_and_not_before() {
    let p = Place::new("start");
    let mut c = Client::new(&p);
    c.say(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{}}}"#);
    assert_eq!(c.hear().at("result.serverInfo.name").text(), "windfall");
    std::thread::sleep(Duration::from_millis(300));
    assert!(p.asked().is_empty(), "nobody has asked for anything");
    c.call(2, "look();");
    let a = c.hear();
    assert!(!a.at("result.isError").is_true() && a.at("result.content.0.text").text().contains("look();"), "{a}");
    // It is known who asks: these tests' own program, and not the one in between.
    let me = std::env::current_exe().unwrap();
    let from = p.until("the call", |j| j.get("asked").text() == "look();");
    assert_eq!((from.at("from.program").text(), from.at("from.name").text(), from.at("from.pid").int()), (me.to_str().unwrap(), me.file_stem().unwrap().to_str().unwrap(), Some(std::process::id() as i64)));
    assert!(from.at("from.mark").str().is_some() && from.at("from.ours").is_null());
    // It goes by itself when the client lets go.
    drop(c.child.stdin.take());
    let t = Instant::now();
    assert_eq!(c.child.wait().unwrap().code(), Some(0));
    assert!(t.elapsed() < Duration::from_secs(2));
}

#[test]
fn many_that_come_at_once_all_get_the_one_windfall() {
    let p = Place::new("many");
    let mut all: Vec<Client> = (0..6).map(|_| Client::new(&p)).collect();
    for c in &mut all { c.call(7, "look();"); }
    for c in &mut all { let a = c.hear(); assert!(a.get("id").int() == Some(7) && !a.at("result.isError").is_true(), "{a}"); }
    assert_eq!(p.asked().iter().filter(|j| j.get("open").is_true()).count(), 1);
    for mut c in all { drop(c.child.stdin.take()); assert_eq!(c.child.wait().unwrap().code(), Some(0)); }
}

#[test]
fn an_assistant_of_ours_is_known_by_its_key() {
    let p = Place::new("own");
    let mut app = p.start(&["--quietly", "--own"]);
    let j = p.until("the call", |j| j.get("asked").text() == "from us");
    assert_eq!(j.at("from.ours").text(), "a talk", "{j}");
    assert!(p.until("the answer", |j| j.has("answer")).at("answer.result.content.0.text").text().contains("from us"));
    let _ = (app.kill(), app.wait());
}

#[test]
fn whoever_is_ended_from_outside_leaves_nothing_running() {
    let p = Place::new("ended");
    let mut app = p.start(&["--quietly"]);
    p.until("the door", |j| j.get("open").is_true());
    let mut c = Client::new(&p);
    c.call(1, "rest 60");
    p.until("the call", |j| j.get("began").text() == "rest 60");
    c.child.kill().unwrap();
    let _ = c.child.wait();
    let r = p.until("the stop", |j| j.get("asked").text() == "rest 60");
    assert!(r.get("stopped").is_true() && r.get("ms").int().is_some_and(|m| m < 30_000));
    // The other way round: the app is ended in the middle of a call, and the client is told.
    let mut c = Client::new(&p);
    c.call(1, "rest 61");
    p.until("the call", |j| j.get("began").text() == "rest 61");
    app.kill().unwrap();
    let _ = app.wait();
    let a = c.hear();
    assert!(a.at("result.isError").is_true() && a.at("result.content.0.text").text().contains("ended while"), "{a}");
    let _ = c.child.kill();
    let _ = c.child.wait();
}
