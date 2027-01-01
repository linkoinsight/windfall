//! The app's side and the client's side, against each other in one process, on a pipe of their own.
use crate::pipe::{self, Out, raw};
use crate::who::{self, Running};
use crate::*;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, Once, mpsc};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::obj;

/// Before anything else: a data folder and a pipe of our own.
pub fn apart() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // One that these tests have started has theirs already.
        if std::env::var_os("WF_DOOR_TEST_DOES").is_some() { assert!(!files::trial().is_empty()); return; }
        let at = std::env::temp_dir().join(format!("wf-door-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        // Tests run on several threads, and none of them has asked for one of these two before it came through here.
        unsafe { std::env::set_var("WINDFALL_HOME", &at); std::env::set_var("WINDFALL_TRIAL", format!("doortest{}", std::process::id())); }
        assert!(files::home() == at && !files::trial().is_empty());
    });
}
/// There is one pipe, and one test has it at a time.
pub fn alone() -> MutexGuard<'static, ()> { static ONE: Mutex<()> = Mutex::new(()); apart(); ONE.lock().unwrap_or_else(|e| e.into_inner()) }

/// An app: what it was asked goes to the test, and some of it is answered here.
pub fn app() -> (Door, mpsc::Receiver<Call>) {
    let (to, from) = mpsc::channel();
    let door = Door::open(Box::new(move |c: Call| {
        let text = |t: &str| Ok(vec![Part::Text(t.into())]);
        match &c.what {
            Asked::Script(s) if s == "quick" => c.answer.give(text("quick"), false),
            Asked::Script(s) if s == "long" => c.answer.give(text(&"x".repeat(20 << 20)), false),
            Asked::Script(s) if s.len() > 1 << 20 => { let n = s.len(); c.answer.give(text(&n.to_string()), false) }
            Asked::Memory => c.answer.give(text("remembered"), false),
            _ => { let _ = to.send(c); }
        }
    })).unwrap();
    (door, from)
}

/// One who calls, line by line.
struct Client { out: Arc<Out>, lines: mpsc::Receiver<Json>, over: mpsc::Receiver<()> }
impl Client {
    fn new(first: &str) -> Client {
        let h = pipe::call(&pipe::name(), Duration::from_secs(5)).expect("nobody listens");
        let (out, (to, lines), (end, over)) = (Arc::new(Out::new().unwrap()), mpsc::channel(), mpsc::channel());
        let (o, first) = (out.clone(), first.to_string());
        std::thread::spawn(move || { pipe::talk(raw(&h), &o, first, &mut |l| { let _ = to.send(Json::parse(std::str::from_utf8(l.unwrap()).unwrap()).unwrap()); true }); let _ = end.send(()); });
        Client { out, lines, over }
    }
    fn say(&self, s: &str) { assert!(self.out.put(0, s.into())); }
    fn ask(&self, id: i64, method: &str, params: Json) { self.say(&obj! { "id": id, "method": method, "params": params }.to_string()); }
    fn hear(&self) -> Json { self.lines.recv_timeout(Duration::from_secs(20)).expect("no answer") }
    fn is_over(&self) -> bool { self.over.recv_timeout(Duration::from_secs(3)).is_ok() }
}
impl Drop for Client { fn drop(&mut self) { self.out.end(); } }
fn script(s: &str) -> Json { obj! { "script": s } }
pub fn next(from: &mpsc::Receiver<Call>) -> Call { from.recv_timeout(Duration::from_secs(20)).expect("the app was not asked") }

#[test]
fn what_is_asked_is_answered() {
    let _one = alone();
    let (_door, asked) = app();
    let c = Client::new("");
    c.ask(1, "hello", obj! { "version": "0.18.0" });
    assert_eq!(c.hear().to_string(), format!(r#"{{"id":1,"ok":true,"result":{{"version":"{}","ours":false}}}}"#, env!("CARGO_PKG_VERSION")));
    c.ask(2, "ping", Json::Null);
    assert_eq!(c.hear().at("result.version").text(), env!("CARGO_PKG_VERSION"));
    c.ask(3, "script", script("look();"));
    let call = next(&asked);
    assert_eq!((call.what.clone(), call.from.ours.clone(), call.stop.is_set()), (Asked::Script("look();".into()), None, false));
    call.answer.give(Ok(vec![Part::Text("one\ntwo".into()), Part::Picture(b"\x89PNG....".to_vec()), Part::Picture(b"\xff\xd8..".to_vec())]), true);
    assert_eq!(c.hear().to_string(), r#"{"id":3,"ok":true,"result":{"parts":[{"text":"one\ntwo"},{"picture":"iVBORy4uLi4=","type":"image/png"},{"picture":"/9guLg==","type":"image/jpeg"}],"last":true}}"#);
    c.ask(4, "script", script("no"));
    next(&asked).answer.give(Err("it \"cannot\" be".into()), false);
    assert_eq!(c.hear().to_string(), r#"{"id":4,"ok":false,"error":"it \"cannot\" be"}"#);
    c.ask(5, "script", script("dropped"));
    drop(next(&asked));
    assert!(c.hear().get("error").text().starts_with("nothing came of it"));
    c.ask(6, "memory", Json::Null);
    assert_eq!(c.hear().at("result.text").text(), "remembered");
    // Any id, and none.
    c.say(r#"{"id":"a-1","method":"script","params":{"script":"quick"}}"#);
    assert_eq!(c.hear().get("id").text(), "a-1");
    c.say(r#"{"id":7,"method":"script"}"#);
    c.say(r#"{"id":8,"method":"hello"}"#);
    c.say(r#"{"id":9,"method":"set_safety_mode","params":{"mode":"FullLive"}}"#);
    for has in ["needs a", "first line", "set by the person"] { let a = c.hear(); assert!(a.get("error").text().contains(has), "{a}"); }
    // 0.17's own program: no greeting, a role it says itself, and answers in the form it reads.
    let old = Client::new("");
    old.say(r#"{"id":"1","method":"get_world","params":{},"role":"Talk"}"#);
    let call = next(&asked);
    assert_eq!((call.what.clone(), call.from.ours.clone()), (Asked::Script("look();".into()), None));
    call.answer.give(Ok(vec![Part::Text("[1] Button \"Save\"".into())]), false);
    let a = old.hear();
    assert_eq!((a.get("ok").is_true(), a.at("result.activeUiTree.elements.0.controlType").text()), (true, "[1] Button \"Save\""));
}

#[test]
fn the_caller_is_gone_and_the_call_is_stopped_at_once() {
    let _one = alone();
    let (_door, asked) = app();
    let mut worst = Duration::ZERO;
    for i in 0..20 {
        let c = Client::new("");
        c.ask(i, "script", script("work"));
        let call = next(&asked);
        assert!(!call.stop.is_set());
        let t = Instant::now();
        drop(c);
        assert!(!call.stop.rest(Duration::from_secs(2)), "it goes on for nobody");
        worst = worst.max(t.elapsed());
        // An answer to nobody hurts nobody.
        call.answer.give(Ok(Vec::new()), false);
    }
    eprintln!("stopped within {worst:?} of the caller's going, the worst of 20");
    assert!(worst < Duration::from_millis(50), "{worst:?}");
    // Taken back: only that one.
    let c = Client::new("");
    c.ask(1, "script", script("a"));
    let a = next(&asked);
    c.ask(2, "script", script("b"));
    let b = next(&asked);
    c.say(r#"{"method":"cancel","params":{"id":1}}"#);
    assert!(!a.stop.rest(Duration::from_secs(2)) && !b.stop.is_set());
    a.answer.give(Err("stopped".into()), false);
    assert_eq!(c.hear().get("id").int(), Some(1));
}

#[test]
fn many_at_once_and_one_that_never_reads_holds_up_nobody() {
    let _one = alone();
    let (_door, asked) = app();
    // Asks for a hundred megabytes and reads nothing of it.
    let deaf = pipe::call(&pipe::name(), Duration::from_secs(1)).unwrap();
    let mut f = std::fs::File::from(deaf);
    for i in 0..5 { f.write_all(format!("{{\"id\":{i},\"method\":\"script\",\"params\":{{\"script\":\"long\"}}}}\n").as_bytes()).unwrap(); }
    std::thread::sleep(Duration::from_millis(300));
    let t = Instant::now();
    let all: Vec<_> = (0..30).map(|n| std::thread::spawn(move || {
        let c = Client::new("");
        let mut worst = Duration::ZERO;
        for i in 0..20 { let t = Instant::now(); c.ask(n * 100 + i, "script", script("quick")); assert_eq!(c.hear().get("id").int(), Some(n * 100 + i)); worst = worst.max(t.elapsed()); }
        worst
    })).collect();
    let worst = all.into_iter().map(|t| t.join().unwrap()).max().unwrap();
    eprintln!("30 callers, 20 calls each, in {:?}; the slowest call took {worst:?}", t.elapsed());
    assert!(worst < Duration::from_secs(2));
    // One program cannot take all the places, and what it is told of it reaches it.
    let have: Vec<Client> = (0..39).map(|i| { let c = Client::new(""); c.ask(i, "ping", Json::Null); assert!(c.hear().get("ok").is_true()); c }).collect();
    let c = Client::new("{\"id\":1,\"method\":\"ping\"}\n");
    assert!(c.hear().get("error").text().contains("too many connections") && c.is_over());
    drop(have);
    drop(f);
    // More at once from one than it may have.
    let c = Client::new("");
    for i in 0..70 { c.ask(i, "script", script("work")); }
    let refused = (0..6).map(|_| c.hear()).filter(|a| a.get("error").text().contains("too many at once")).count();
    assert_eq!(refused, 6);
    let calls: Vec<Call> = (0..64).map(|_| next(&asked)).collect();
    drop(c);
    for c in &calls { assert!(!c.stop.rest(Duration::from_secs(2))); }
}

#[test]
fn rubbish_and_very_long_lines() {
    let _one = alone();
    let (_door, _asked) = app();
    for (what, says) in [(&b"GET / HTTP/1.1\r\n\r\n"[..], "one JSON object"), (b"[1,2]\n", "one JSON object"), (b"{\"id\":1\n", "one JSON object"), (b"\xff\xfe\x00\n", "no UTF-8"), (b"null\n", "one JSON object")] {
        let mut f = std::fs::File::from(pipe::call(&pipe::name(), Duration::from_secs(1)).unwrap());
        f.write_all(what).unwrap();
        // It ends the connection, and says why before that.
        let mut all = String::new();
        let _ = f.read_to_string(&mut all);
        assert!(all.contains(says) && all.starts_with("{\"id\":null,\"ok\":false"), "{all}");
    }
    // As deep as it may be, on the small stack there is, and deeper.
    for (one, end) in [("[", "]"), ("{\"a\":", "}")] {
        for (n, says) in [(195, "\"status\":\"ok\""), (100_000, "one JSON object")] {
            let c = Client::new(&format!("{{\"id\":1,\"method\":\"ping\",\"params\":{}1{}}}\n", one.repeat(n), end.repeat(n)));
            assert!(c.hear().to_string().contains(says));
        }
    }
    // Ended in the middle of a line, and before the first one.
    let mut f = std::fs::File::from(pipe::call(&pipe::name(), Duration::from_secs(1)).unwrap());
    f.write_all(b"{\"id\":1,\"method\":\"scr").unwrap();
    drop(f);
    for _ in 0..200 { drop(pipe::call(&pipe::name(), Duration::from_secs(1))); }
    let c = Client::new("\u{feff}{\"id\":1,\"method\":\"ping\"}\r\n\r\n  \n");
    assert!(c.hear().get("ok").is_true());
    // As long as it may be, and a little longer.
    let long = "x".repeat((32 << 20) - 100);
    let t = Instant::now();
    c.ask(2, "script", script(&long));
    assert_eq!(c.hear().at("result.parts.0.text").text(), long.len().to_string());
    eprintln!("32 MB came through in {:?}", t.elapsed());
    c.ask(3, "script", script(&(long + &"x".repeat(200))));
    assert!(c.hear().get("error").text().contains("32 MB") && c.is_over());
    assert!({ let c = Client::new("{\"id\":1,\"method\":\"ping\"}\n"); c.hear().get("ok").is_true() });
}

/// Two people are signed in, and the other one's Windfall came first: its pipe lets us know of it and no more.
#[test]
fn another_person_who_is_signed_in_has_the_usual_name() {
    use windows::Win32::Security::Authorization::*;
    use windows::Win32::Security::*;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Pipes::*;
    let _one = alone();
    let mut d = PSECURITY_DESCRIPTOR::default();
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(windows::core::w!("D:P(A;;GA;;;SY)"), 1, &mut d, None) }.unwrap();
    let theirs = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() };
    let there = pipe::own(unsafe { CreateNamedPipeW(windows::core::PCWSTR(pipe::name().as_ptr()), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE, 255, 1024, 1024, 0, Some(&theirs)) });
    assert!(pipe::is(&pipe::call(&pipe::name(), Duration::ZERO).unwrap_err(), windows::Win32::Foundation::ERROR_ACCESS_DENIED));
    let (door, _asked) = app();
    assert_eq!(crate::mcp::ask_once("quick"), "quick");
    // One each: ours is there already.
    assert!(Door::open(Box::new(|_| {})).is_err());
    // They sign out, and ours is found all the same.
    drop(there);
    assert_eq!(crate::mcp::ask_once("quick"), "quick");
    drop(door);
}

#[test]
fn the_pipe_is_for_one_person_and_nobody_stands_beside_us() {
    use windows::Win32::Security::Authorization::*;
    use windows::Win32::Security::*;
    let _one = alone();
    let (door, _asked) = app();
    let c = pipe::call(&pipe::name(), Duration::from_secs(1)).unwrap();
    // Who may do what, as Windows writes it down.
    let mut d = PSECURITY_DESCRIPTOR::default();
    assert_eq!(unsafe { GetSecurityInfo(raw(&c), SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION, None, None, None, None, Some(&mut d)) }.0, 0);
    let mut s = windows::core::PWSTR::null();
    unsafe { ConvertSecurityDescriptorToStringSecurityDescriptorW(d, 1, DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION, &mut s, None) }.unwrap();
    let s = unsafe { s.to_string() }.unwrap();
    eprintln!("rights: {}", s.replace(|c: char| c.is_ascii_digit(), "9"));
    assert_eq!(s.matches("(A;").count(), 1);
    // LA: how Windows writes the administrator it was set up with, who is the one at work on GitHub's computers.
    assert!((s.starts_with("D:P(A;;FA;;;S-1-") || s.starts_with("D:P(A;;FA;;;LA)")) && s.contains("(ML;;NWNR;;;ME)"));
    // Over the net, this computer included, it is shut.
    let far = String::from_utf16_lossy(&pipe::name()).trim_end_matches('\0').replace("\\\\.\\", "\\\\127.0.0.1\\");
    assert!(std::fs::OpenOptions::new().read(true).write(true).open(&far).is_err());
    // No place beside ours, no second door.
    assert!(pipe::places(&pipe::name(), 255).is_err());
    let e = Door::open(Box::new(|_| {})).err().unwrap();
    assert!(e.contains(&*std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy()), "{e}");
    let mut one = pipe::name();
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Pipes::*;
    let h = unsafe { CreateNamedPipeW(windows::core::PCWSTR(one.as_mut_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE, 255, 1024, 1024, 0, None) };
    assert!(h.is_invalid(), "somebody could stand beside us");
    drop(c);
    drop(door);
    // It is free at once for the next.
    drop(app());
    drop(app());
}

#[test]
fn a_key_is_worth_nothing_outside_of_the_family_and_nothing_when_it_is_taken_away() {
    let _one = alone();
    let (door, asked) = app();
    let key = door.key_for("talk 1");
    assert!(key.len() == 64 && key != door.key_for("talk 1"));
    // We have the key and were not started by the app.
    let c = Client::new("");
    c.ask(1, "hello", obj! { "key": key.as_str() });
    assert!(!c.hear().at("result.ours").is_true());
    c.ask(2, "script", script("look();"));
    assert_eq!(next(&asked).from.ours, None);
    door.take_away("no such key");
    door.take_away(&key);
}

#[test]
fn a_number_that_went_to_another_program_is_not_believed() {
    let me = Running::with(std::process::id()).unwrap();
    assert!(who::is_same(&me.file, &std::env::current_exe().unwrap()));
    assert!(me.parent().is_some());
    assert!(me.born_at(0).parent().is_none(), "a parent that is younger than its child");
    let _one = alone();
    let mine = pipe::places(&pipe::name(), 1).unwrap();
    let mut g = pipe::Going::new(raw(&mine[0])).unwrap();
    assert!(g.listen());
    let there = pipe::call(&pipe::name(), Duration::from_secs(1)).unwrap();
    assert!(Running::at(raw(&mine[0]), who::now()).is_some_and(|r| r.pid == std::process::id()));
    assert!(Running::at(raw(&mine[0]), 1).is_none(), "one that was born after it called");
    assert!(Running::holds(raw(&there)).is_some_and(|r| r.is_program(&std::env::current_exe().unwrap()) && !r.is_program(std::path::Path::new("C:\\Windows\\explorer.exe"))));
}

/// Whoever gets a picture that is called something else than it is refuses it, and may refuse the whole talk from then on.
#[test]
fn a_picture_is_called_what_it_is() {
    for (begins, is) in [(&b"\x89PNG\r\n"[..], "image/png"), (b"\xff\xd8\xff\xe0", "image/jpeg"), (b"GIF89a", "image/gif"), (b"RIFF\0\0\0\0WEBP", "image/webp")] { assert_eq!(crate::door::type_of(begins), is); }
}
