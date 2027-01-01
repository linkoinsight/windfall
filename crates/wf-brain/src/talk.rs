//! What all talks have in common: who reads, who writes, who tells, and what happens when the other side dies, hangs or writes rubbish.
//! What is said and in which tongue is a [`Tongue`]: it is told what came, and says what is to be written and told. It never waits and never
//! reads or writes itself, so every one of them can be tried on lines that were kept.
//!
//! Three threads for each: one reads, one writes (somebody who does not read holds nobody else up), and one tells the events in order, keeps
//! the time and sees to the end. Nothing is told while the lock is held, so whoever is told may answer there and then.
use crate::child::{Child, LONGEST, lines};
use crate::pieces::note;
use crate::{Brain, Event, Message, Part, Thought, Why, responses};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use wf_base::json::Json;
use wf_base::stop::Stop;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::*;

/// What is to be done after a tongue has been told something.
#[derive(Default)]
pub(crate) struct Out { pub lines: Vec<String>, pub events: Vec<Event>, /** Nothing more is to be had from it: it is ended at once. */ pub give_up: bool, /** For those who came in through the [`crate::door`]. */ pub door: Vec<(u64, Json)> }
impl Out {
    pub fn write(&mut self, j: Json) { self.lines.push(j.to_string()); }
    pub fn tell(&mut self, e: Event) { self.events.push(e); }
}

pub(crate) trait Tongue: Send {
    fn begin(&mut self, o: &mut Out);
    fn heard(&mut self, j: Json, o: &mut Out);
    fn send(&mut self, m: Message, o: &mut Out) -> Result<(), Why>;
    fn answer(&mut self, id: &str, parts: Vec<Part>, last: bool, o: &mut Out) -> Result<(), Why>;
    fn allow(&mut self, id: &str, yes: bool, why: &str, o: &mut Out) -> Result<(), Why>;
    fn stop(&mut self, o: &mut Out);
    fn set(&mut self, model: Option<&str>, thought: Thought, o: &mut Out);
    fn afresh(&mut self, o: &mut Out);
    /// Something was said through the [`crate::door`] by this guest. None: the guest is gone.
    fn at_door(&mut self, _guest: u64, _said: Option<Json>, _o: &mut Out) {}
    /// When it wants to hear that nothing came.
    fn until(&self) -> Option<Instant>;
    fn late(&mut self, o: &mut Out);
    /// It has ended by itself. `last` is what it wrote beside the line, such as why it would not start.
    fn gone(&mut self, last: &str, o: &mut Out);
}

/// One turn, from what was sent to the end of it.
pub(crate) struct Turn {
    pub from: Instant, pub heard: Instant, pub first: Option<u32>, pub rounds: u32, pub has_said: bool, pub ending: Option<Ending>,
    pub read: u64, pub read_again: u64, pub written: u64,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Ending { pub since: Instant, /** The last answer ended it; else it was stopped. */ pub done: bool, pub pressed: bool }
impl Turn {
    pub fn new() -> Turn { let now = Instant::now(); Turn { from: now, heard: now, first: None, rounds: 0, has_said: false, ending: None, read: 0, read_again: 0, written: 0 } }
    pub fn first_word(&mut self) { if self.first.is_none() { self.first = Some(self.from.elapsed().as_millis() as u32); } }
    pub fn end(&mut self, done: bool) { if self.ending.is_none() { self.ending = Some(Ending { since: Instant::now(), done, pressed: !done }); } }
    pub fn cost(&self) -> crate::Cost { crate::Cost { read: self.read, read_again: self.read_again, written: self.written, dollars: None, first_word_ms: self.first, rounds: self.rounds } }
}

struct Wake(HANDLE);
// SAFETY: an event may be set and waited for from any thread. It is closed when the last who holds the `Core` lets go.
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}
impl Drop for Wake { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }

struct It {
    tongue: Box<dyn Tongue>, events: VecDeque<Event>, to: Option<Sender<String>>,
    /// Since when it is on its way out, and whether that was our will.
    ending: Option<Instant>, is_our_will: bool,
    /// Nothing more can be read from it.
    is_read_out: bool, is_gone: bool,
    /// What it wrote that is no message, the last of it.
    beside: String,
    net: Option<Arc<responses::Line>>,
    guests: Vec<(u64, Sender<String>)>,
}
pub(crate) struct Core { it: Mutex<It>, wake: Wake, /** Set when the talk is over: nobody is let in any more. */ pub over: Stop }

/// So long it has to end by itself once its line is closed.
const GRACE: Duration = Duration::from_millis(1500);

impl Core {
    fn new(tongue: Box<dyn Tongue>) -> (Arc<Core>, Receiver<String>) {
        let (to, lines) = channel();
        let wake = Wake(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default());
        (Arc::new(Core { it: Mutex::new(It { tongue, events: VecDeque::new(), to: Some(to), ending: None, is_our_will: false, is_read_out: false, is_gone: false, beside: String::new(), net: None, guests: Vec::new() }), wake, over: Stop::new() }), lines)
    }
    fn lock(&self) -> MutexGuard<'_, It> { self.it.lock().unwrap_or_else(|e| e.into_inner()) }
    fn nudge(&self) { let _ = unsafe { SetEvent(self.wake.0) }; }

    /// Has the tongue do something, and sees to what comes of it, all in the order it was said. None when nobody is there any more.
    pub fn with<R>(&self, f: impl FnOnce(&mut dyn Tongue, &mut Out) -> R) -> Option<R> {
        let mut it = self.lock();
        if it.is_gone { return None; }
        let mut o = Out::default();
        let r = f(&mut *it.tongue, &mut o);
        it.take(o);
        drop(it);
        self.nudge();
        Some(r)
    }

    pub fn end(&self) { self.lock().is_our_will = true; self.leave(); }
    fn leave(&self) {
        let mut it = self.lock();
        it.to = None;
        if let Some(l) = &it.net { l.cut(); }
        if it.ending.is_none() { it.ending = Some(Instant::now()); }
        drop(it);
        self.nudge();
    }

    /// Somebody came in, or has left.
    pub fn guest(&self, who: u64, to: Option<Sender<String>>) { let mut it = self.lock(); it.guests.retain(|g| g.0 != who); if let Some(to) = to && !it.is_gone { it.guests.push((who, to)); } }

    /// Waits so long, or until there is something to tell. True when the process has ended.
    fn wait(&self, process: Option<HANDLE>, until: Option<Instant>) -> bool {
        let time = until.map_or(INFINITE, |u| u.saturating_duration_since(Instant::now()).as_millis().min(3_600_000) as u32 + 1);
        match process {
            Some(p) => unsafe { WaitForMultipleObjects(&[self.wake.0, p], false, time) }.0 == WAIT_OBJECT_0.0 + 1,
            None => { unsafe { WaitForSingleObject(self.wake.0, time) }; false }
        }
    }

    /// The thread that tells. It is the last to leave.
    fn tell_all(&self, child: Option<Child>, tell: &(dyn Fn(Event) + Send + Sync)) {
        let process = child.as_ref().map(Child::process);
        loop {
            let (events, until, ending, is_read_out) = { let mut it = self.lock(); (std::mem::take(&mut it.events), it.tongue.until(), it.ending, it.is_read_out) };
            for e in events { tell(e); }
            let now = Instant::now();
            let mut has_ended = process.is_none() && ending.is_some();
            if ending.is_some_and(|t| now >= t + GRACE) && let Some(c) = &child { c.end(); has_ended = c.code(Duration::from_secs(2)).is_some(); }
            if is_read_out && ending.is_none() { self.leave(); continue; }
            has_ended = has_ended || self.wait(process, ending.map(|t| t + GRACE).or(until));
            if has_ended { break; }
            if ending.is_none() && until.is_some_and(|u| Instant::now() >= u) { self.with(|t, o| if t.until().is_some_and(|u| Instant::now() >= u) { t.late(o) }); }
        }
        // What it wrote last is still on its way.
        if process.is_some() { let most = Instant::now() + Duration::from_millis(300); while !self.lock().is_read_out && Instant::now() < most { self.wait(None, Some(most)); } }
        if let Some(c) = &child { c.end(); }
        let events = {
            let mut it = self.lock();
            let (mut o, beside) = (Out::default(), std::mem::take(&mut it.beside));
            if !it.is_our_will { it.tongue.gone(&beside, &mut o); }
            it.take(o);
            (it.to, it.is_gone) = (None, true);
            it.guests.clear();
            it.events.push_back(Event::Gone);
            std::mem::take(&mut it.events)
        };
        self.over.set();
        for e in events { tell(e); }
    }
}
impl It {
    fn take(&mut self, o: Out) {
        if let Some(to) = &self.to { for l in o.lines { let _ = to.send(l); } }
        self.events.extend(o.events);
        for (who, j) in o.door { if let Some((_, to)) = self.guests.iter().find(|g| g.0 == who) { let _ = to.send(j.to_string()); } }
        if o.give_up { if let Some(l) = &self.net { l.cut(); } (self.to, self.is_our_will) = (None, true); self.ending = Some(Instant::now().checked_sub(GRACE).unwrap_or_else(Instant::now)); }
    }
}

/// What is handed out. When nobody holds it any more, the assistant is ended.
pub(crate) struct Talk(pub Arc<Core>);
impl Drop for Talk { fn drop(&mut self) { self.0.end(); } }
impl Brain for Talk {
    fn send(&self, m: Message) -> Result<(), Why> { self.0.with(|t, o| t.send(m, o)).unwrap_or(Err(Why::NotThere)) }
    fn answer(&self, id: &str, parts: Vec<Part>, last: bool) -> Result<(), Why> { self.0.with(|t, o| t.answer(id, parts, last, o)).unwrap_or(Err(Why::NotThere)) }
    fn allow(&self, id: &str, yes: bool, why: &str) -> Result<(), Why> { self.0.with(|t, o| t.allow(id, yes, why, o)).unwrap_or(Err(Why::NotThere)) }
    fn stop(&self) { self.0.with(|t, o| t.stop(o)); }
    fn set(&self, model: Option<&str>, thought: Thought) { self.0.with(|t, o| t.set(model, thought, o)); }
    fn afresh(&self) { self.0.with(|t, o| t.afresh(o)); }
    fn end(&self) { self.0.end(); }
}

/// Where it works. When nothing was said it is an empty folder of our own, so that nothing of the person's is read by the way.
pub(crate) fn own_folder(wanted: &Path) -> Result<PathBuf, (Why, String)> {
    let f = if wanted.as_os_str().is_empty() { wf_base::files::home().join("brain") } else { wanted.to_path_buf() };
    std::fs::create_dir_all(&f).map_err(|e| (Why::Other, format!("The folder it is to work in is not to be had: {e}")))?;
    Ok(f)
}

fn thread(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), (Why, String)> {
    std::thread::Builder::new().name(name.into()).stack_size(512 << 10).spawn(f).map(|_| ()).map_err(|e| (Why::Other, format!("Windows gave no thread: {e}")))
}

/// Every line of a talk in a file, for finding out what an assistant really says. Only in a build for trying things: everything is in there.
fn keep(way: char, line: &str) {
    if !cfg!(debug_assertions) { return; }
    let Some(file) = std::env::var_os("WF_BRAIN_LINES") else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) { let _ = f.write_all(format!("{} {way} {line}\n", wf_base::time::now() as u64).as_bytes()); }
}

/// A talk with a program, one JSON object a line.
pub(crate) fn with_child(id: &str, mut child: Child, tongue: Box<dyn Tongue>, tell: Box<dyn Fn(Event) + Send + Sync>) -> Result<Arc<Core>, (Why, String)> {
    let (core, lines_to_write) = Core::new(tongue);
    let (input, output, errors) = (child.input.take(), child.output.take(), child.errors.take());
    let name = format!("brain-{id}");
    if let Some(mut to) = input {
        thread(&name, move || for l in lines_to_write { keep('>', &l); let mut l = l.into_bytes(); l.push(b'\n'); if to.write_all(&l).is_err() { break; } })?;
    }
    if let Some(from) = output {
        let core = core.clone();
        thread(&name, move || {
            lines(from, LONGEST, &mut |l| {
                let Some(l) = l else { note("a line longer than any true one was passed over"); return };
                let text = String::from_utf8_lossy(l);
                let text = text.trim();
                keep('<', text);
                if !text.starts_with('{') { core.beside(text); return; }
                match Json::parse(text) { Ok(j) => { core.with(|t, o| t.heard(j, o)); } Err(e) => note(format!("a line that is no JSON: {e}")) }
            });
            core.lock().is_read_out = true;
            core.nudge();
        })?;
    }
    if let Some(mut from) = errors {
        let core = core.clone();
        thread(&name, move || { let mut b = vec![0u8; 4096]; while let Ok(n) = from.read(&mut b) { if n == 0 { break; } core.beside(&String::from_utf8_lossy(b.get(..n).unwrap_or_default())); } })?;
    }
    let teller = core.clone();
    thread(&name, move || teller.tell_all(Some(child), &*tell))?;
    core.with(|t, o| t.begin(o));
    Ok(core)
}

/// A talk with nobody but a server.
pub(crate) fn over_net(tongue: Box<dyn Tongue>, line: Arc<responses::Line>, place: responses::Place, tell: Box<dyn Fn(Event) + Send + Sync>) -> Result<Arc<Core>, (Why, String)> {
    let (core, lines) = Core::new(tongue);
    core.lock().net = Some(line.clone());
    let (asker, teller) = (core.clone(), core.clone());
    thread("brain-net", move || responses::ask_all(lines, &line, &place, &asker))?;
    thread("brain-net", move || teller.tell_all(None, &*tell))?;
    core.with(|t, o| t.begin(o));
    Ok(core)
}

impl Core {
    /// Kept for the case that it ends by itself: never written to the log, since nobody knows what is in it.
    fn beside(&self, text: &str) {
        if text.is_empty() { return; }
        let mut it = self.lock();
        it.beside.push_str(text);
        it.beside.push('\n');
        if it.beside.len() > 4000 { let from = (it.beside.len() - 2000..).find(|&i| it.beside.is_char_boundary(i)).unwrap_or(0); it.beside.drain(..from); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::child::How;
    use crate::{Start, Tool};
    use std::io::BufRead;
    use std::sync::mpsc::RecvTimeoutError;

    /// The other side: this same program, started once more, playing an assistant that behaves badly.
    #[test]
    #[ignore = "is started by the others"]
    fn pretend() {
        let Ok(role) = std::env::var("WF_PRETEND") else { return };
        let mut out = std::io::stdout();
        let mut say = |l: &str| { let _ = out.write_all(l.as_bytes()); let _ = out.write_all(b"\n"); let _ = out.flush(); };
        let text = |t: &str| format!(r#"{{"type":"stream_event","parent_tool_use_id":null,"event":{{"type":"content_block_delta","delta":{{"type":"text_delta","text":"{t}"}}}}}}"#);
        if role == "sleeps" || role == "deaf" { std::thread::sleep(Duration::from_secs(60)); return; }
        for l in std::io::stdin().lock().lines() {
            let Ok(j) = Json::parse(&l.unwrap()) else { continue };
            match (j.get("type").text(), j.at("request.subtype").text(), role.as_str()) {
                ("control_request", "initialize", "mute") => {}
                ("control_request", "initialize", _) => say(&format!(r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"{}","response":{{}}}}}}"#, j.get("request_id").text())),
                ("control_request", "interrupt", _) => {}
                ("user", _, "dies") => { eprintln!("Error: connect ECONNREFUSED"); std::process::exit(3); }
                ("user", _, "rubbish") => {
                    say("Warning: something is old");
                    say(r#"{"type":"stream_event","event":{"#);
                    say(r#"{"type":["what"],"event":7,"message":{"content":"x"}}"#);
                    say(r#"{"type":"control_request","request":"no"}"#);
                    say(r#"{"type":"result_of_something_else"}"#);
                    let _ = std::io::stdout().write_all(&[b'{', 0xFF, 0xFE, 0, b'\n']);
                    let long = vec![b'x'; 1 << 20];
                    let _ = std::io::stdout().write_all(b"{\"type\":\"assistant\",\"x\":\"");
                    for _ in 0..50 { let _ = std::io::stdout().write_all(&long); }
                    say("\"}");
                    say(&text("still here"));
                    say(r#"{"type":"result","subtype":"success","is_error":false}"#);
                }
                ("user", _, "family") => {
                    let c = std::process::Command::new(std::env::current_exe().unwrap()).args(ARGS).env("WF_PRETEND", "sleeps").spawn().unwrap();
                    say(&text(&c.id().to_string()));
                    std::process::exit(0);
                }
                _ => {}
            }
        }
    }
    const ARGS: [&str; 4] = ["talk::tests::pretend", "--exact", "--nocapture", "--ignored"];

    fn start(role: &str) -> (Talk, Receiver<Event>) {
        let program = std::env::current_exe().unwrap();
        let child = Child::start(&How { program: &program, args: &ARGS.map(String::from), folder: &std::env::temp_dir(), env: &[("WF_PRETEND".into(), Some(role.into()))], without: &|_| false, shown: None }).unwrap();
        let s = Start { tool: Tool { name: "windfall".into(), script: "script".into(), ..Tool::default() }, ..Start::default() };
        let (tell, heard) = channel();
        let core = with_child("pretend", child, Box::new(crate::claude::Claude::new(&s, String::new(), "m".into(), None, None)), Box::new(move |e| { let _ = tell.send(e); })).unwrap();
        (Talk(core), heard)
    }
    /// Everything until it is gone, or so long.
    fn all(heard: &Receiver<Event>, most: Duration) -> (Vec<Event>, bool) {
        let end = Instant::now() + most;
        let mut all = Vec::new();
        loop { match heard.recv_timeout(end.saturating_duration_since(Instant::now())) { Ok(Event::Gone) => return (all, true), Ok(e) => all.push(e), Err(RecvTimeoutError::Timeout) => return (all, false), Err(_) => panic!("the thread that tells has died") } }
    }
    fn say(t: &str) -> Message { Message { text: t.into(), ..Message::default() } }
    fn is_alive(pid: u32) -> bool {
        let Ok(h) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else { return false };
        let alive = unsafe { WaitForSingleObject(h, 0) } != WAIT_OBJECT_0;
        let _ = unsafe { CloseHandle(h) };
        alive
    }

    #[test]
    fn it_dies_in_the_middle() {
        let (t, heard) = start("dies");
        t.send(say("hello")).unwrap();
        let (told, is_gone) = all(&heard, Duration::from_secs(10));
        assert!(is_gone && matches!(&told[..], [Event::Ready { .. }, Event::Failed(Why::Offline, w)] if w.contains("ECONNREFUSED")), "{told:?}");
        assert_eq!(t.send(say("is anybody there?")), Err(Why::NotThere));
        t.stop();
        t.end();
    }
    #[test]
    fn it_writes_rubbish_and_goes_on() {
        let (t, heard) = start("rubbish");
        t.send(say("hello")).unwrap();
        let mut told = Vec::new();
        while !matches!(told.last(), Some(Event::Over { .. })) { told.push(heard.recv_timeout(Duration::from_secs(20)).unwrap()); }
        assert!(matches!(&told[..], [Event::Ready { .. }, Event::Says(w), Event::Over { .. }] if w == "still here"), "{told:?}");
        let end = Instant::now();
        t.end();
        assert!(all(&heard, Duration::from_secs(5)).1);
        println!("ended after {:?}", end.elapsed());
    }
    #[test]
    fn what_it_started_ends_with_it() {
        let (t, heard) = start("family");
        t.send(say("hello")).unwrap();
        let (told, is_gone) = all(&heard, Duration::from_secs(10));
        let pid = told.iter().find_map(|e| if let Event::Says(p) = e { p.parse::<u32>().ok() } else { None }).unwrap();
        assert!(is_gone);
        let end = Instant::now() + Duration::from_secs(2);
        while is_alive(pid) { assert!(Instant::now() < end, "a process was left behind"); std::thread::sleep(Duration::from_millis(5)); }
        drop(t);
    }
    #[test]
    fn it_neither_reads_nor_answers() {
        let (t, heard) = start("deaf");
        let from = Instant::now();
        // More than any pipe holds.
        t.send(Message { text: "x".repeat(8 << 20), ..Message::default() }).unwrap();
        t.0.with(|_, o| for _ in 0..4 { o.lines.push("y".repeat(1 << 20)); });
        assert!(from.elapsed() < Duration::from_millis(500), "{:?}", from.elapsed());
        t.end();
        assert!(all(&heard, Duration::from_secs(6)).1);
        assert!(from.elapsed() < Duration::from_secs(5), "{:?}", from.elapsed());
    }
    #[test]
    fn it_does_not_stop_when_it_is_told_to() {
        let (t, heard) = start("silent");
        assert!(matches!(heard.recv_timeout(Duration::from_secs(10)), Ok(Event::Ready { .. })));
        t.send(say("hello")).unwrap();
        let from = Instant::now();
        t.stop();
        let (told, is_gone) = all(&heard, Duration::from_secs(8));
        assert!(is_gone && matches!(&told[..], [Event::Over { by_us: true, .. }]), "{told:?}");
        assert!((3000..6000).contains(&from.elapsed().as_millis()), "{:?}", from.elapsed());
    }
    #[test]
    fn nobody_holds_it_any_more() {
        let (t, heard) = start("silent");
        assert!(matches!(heard.recv_timeout(Duration::from_secs(10)), Ok(Event::Ready { .. })));
        drop(t);
        assert!(all(&heard, Duration::from_secs(5)).1);
    }
}
