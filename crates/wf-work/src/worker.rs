//! The worker process: hears the app on its standard input, and has one thread that runs the scripts, one after the other.
use crate::line::{FromWorker, Given, ToWorker};
use crate::told;
use crate::world::{Setup, Sure, World};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use wf_base::json::Json;
use wf_lang::{Fault, Limits, Machine};

/// What the script thread is to do.
enum Job { Script { id: u64, given: Given, pieces: Receiver<Coming> }, See(u64, crate::line::Look), GetReady, Settings(Json, Vec<isize>, bool), Close(String), Undo { n: u64, request: String, id: Option<String>, stop: String } }
enum Coming { Text(String), End, Lost }

/// So long what was done until then may take to be written down when the app goes: longer than any of it takes, and never for good.
const GOES_IN: Duration = Duration::from_secs(20);

pub struct Links { pub undo_folder: PathBuf, pub web_folder: PathBuf, /** The guard of the app: `wf_hands::Guard::join`. */ pub guard: String }

/// Runs until the app is gone. Standard output belongs to the app: nothing else may be written there.
pub fn work(l: Links) -> i32 {
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let tell = { let out = out.clone(); move |m: FromWorker| { if let Ok(mut o) = out.lock() { let _ = o.write_all((m.line() + "\n").as_bytes()).and_then(|()| o.flush()); } } };
    let is_well = attend(BufReader::new(std::io::stdin()), move |answered, sure| {
        let private = wf_eyes::Private::default();
        let eyes = wf_eyes::Eyes::open(private);
        let hands = wf_hands::Hands::new(eyes.clone(), wf_hands::Guard::join(&l.guard));
        wf_files::get_ready();
        // The first judgement waits for nothing.
        std::thread::spawn(wf_safe::warm);
        let world = World::new(Setup { screen: Box::new(crate::screen::Real { eyes, hands }), tell: Box::new(tell.clone()), answers: answered, sure, undo_folder: l.undo_folder, web_folder: l.web_folder });
        tell(FromWorker::Ready);
        world
    });
    if is_well { 0 } else { 1 }
}

/// Does what it hears until the app has gone, and comes back when what was done for the requests is written down: closed half way, the last one could be taken back only
/// after somebody had mended it, and its last change perhaps not at all.
fn attend(from: impl BufRead, world: impl FnOnce(Receiver<(u64, Json)>, Sure) -> Rc<World> + Send + 'static) -> bool {
    let (jobs, todo) = channel::<Job>();
    let (answers, answered) = channel::<(u64, Json)>();
    let (is_over, over) = channel::<()>();
    let sure = Sure::default();
    let script = { let sure = sure.clone(); std::thread::Builder::new().name("script".into()).stack_size(wf_lang::STACK).spawn(move || { scripts(&world(answered, sure.clone()), &todo, &sure); drop(is_over); }) };
    if script.is_err() { return false; }
    listen(from, &jobs, &answers, &sure);
    // The script that is running hears it before its next act, and nothing that waits is begun: only the requests are still closed.
    sure.nobody();
    drop((jobs, answers));
    let _ = over.recv_timeout(GOES_IN);
    true
}

/// Hands each line to whom it is for. Comes back when the app has gone or says so.
fn listen(from: impl BufRead, jobs: &Sender<Job>, answers: &Sender<(u64, Json)>, sure: &Sure) {
    // Those that are still being written. Mostly one; an assistant may write two side by side.
    let mut writing: Vec<(u64, Sender<Coming>)> = Vec::new();
    for line in from.lines() {
        let Ok(line) = line else { break };
        let Some(m) = ToWorker::read(&line) else { wf_base::log::note("work", "a line that nobody understands"); continue };
        let sent = match m {
            ToWorker::Begin { id, given } => {
                let (tx, rx) = channel();
                writing.push((id, tx));
                // One that went wrong while it was written is told nothing more, not its end either.
                if writing.len() > 8 { writing.remove(0); }
                jobs.send(Job::Script { id, given, pieces: rx }).is_ok()
            }
            ToWorker::Piece { id, text } => { if let Some((_, tx)) = writing.iter().find(|w| w.0 == id) { let _ = tx.send(Coming::Text(text)); } true }
            ToWorker::End { id } => { if let Some(i) = writing.iter().position(|w| w.0 == id) { let _ = writing.remove(i).1.send(Coming::End); } true }
            ToWorker::Lost { id } => { if let Some(i) = writing.iter().position(|w| w.0 == id) { let _ = writing.remove(i).1.send(Coming::Lost); } true }
            ToWorker::Sure { request } => { sure.set(&request); true }
            ToWorker::Answer { n, with } => answers.send((n, with)).is_ok(),
            ToWorker::See { n, look } => jobs.send(Job::See(n, look)).is_ok(),
            ToWorker::GetReady => jobs.send(Job::GetReady).is_ok(),
            ToWorker::Settings { private, own, tells, .. } => jobs.send(Job::Settings(private, own, tells)).is_ok(),
            ToWorker::Close { request } => jobs.send(Job::Close(request)).is_ok(),
            ToWorker::Undo { n, request, id, stop } => jobs.send(Job::Undo { n, request, id, stop }).is_ok(),
            ToWorker::Quit => break,
        };
        if !sent { break; }
    }
}

/// One after the other, for as long as the app is there.
fn scripts(world: &Rc<World>, todo: &Receiver<Job>, sure: &Sure) {
    // Names last for as long as the talk does.
    let mut machine: Option<(String, Machine)> = None;
    loop {
        let job = match todo.recv_timeout(Duration::from_secs(60)) {
            Ok(j) => j,
            // Nothing to do: a browser that nobody has used for a while gives its memory back.
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => { world.rest_web(); continue }
            Err(_) => break,
        };
        if sure.is_nobody() && !matches!(job, Job::Close(_)) { continue; }
        match job {
            Job::GetReady => world.screen.get_ready(),
            Job::Settings(p, own, tells) => { world.tells_facts(tells); let l = |k: &str| p.get(k).list().iter().filter_map(|j| j.str().map(str::to_string)).collect(); world.is_private_there(wf_web::Private { titles: l("titles"), fields: l("fields") }); world.screen.settings(wf_eyes::Private { programs: l("programs"), titles: l("titles"), fields: l("fields") }, own); }
            Job::Close(r) => world.close(&r),
            Job::Undo { n, request, id, stop } => { let (back, not) = world.undo(&request, id.as_deref(), &if stop.is_empty() { wf_base::stop::Stop::new() } else { wf_base::stop::Stop::named(&stop) }); world.tell(FromWorker::Undone { n, back, not }); }
            Job::See(n, look) => {
                let (text, controls) = told::context(world, n, &look.since, if look.most == 0 { 9000 } else { look.most });
                let picture = if controls < look.picture_under { picture(world) } else { None };
                let window = world.screen.front().map_or(Json::Null, |w| wf_base::obj! { "title": w.title, "app": w.app, "appName": w.app_name, "private": w.is_private, "fullScreen": w.is_full_screen });
                world.tell(FromWorker::Seen { n, text, picture, window });
            }
            Job::Script { id, given, pieces } => {
                if machine.as_ref().is_none_or(|(t, _)| *t != given.talk) { machine = Some((given.talk.clone(), Machine::new(world.clone(), Limits::default()))); }
                let Some((_, m)) = &machine else { continue };
                world.begin(id, given);
                let stop = world.stop();
                let (mut over, mut idle) = (false, 0);
                let end = m.run_while(&mut || loop {
                    if over { return Ok(None); }
                    match pieces.recv_timeout(Duration::from_millis(15)) {
                        Ok(Coming::Text(t)) => { idle = 0; return Ok(Some(t)); }
                        Ok(Coming::End) => { over = true; return Ok(None); }
                        Ok(Coming::Lost) => return Err(Fault::stop("the rest of the script never came")),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            if stop.is_set() { return Err(Fault::stop("the person stopped it")); }
                            // The next line is not written yet, and the person goes on meanwhile.
                            idle += 1;
                            if idle == 40 { world.settle(); }
                        }
                        Err(_) => return Err(Fault::stop("the rest of the script never came")),
                    }
                });
                world.is_through(&end);
                let t = told::told(world, &end);
                world.told_until(&format!("o{id}"));
                world.tell(FromWorker::Over { id, parts: t.parts, finished: t.finished, trouble: t.trouble, acts: t.acts, undo: world.can_undo() });
            }
        }
    }
    // The app went without saying that the request was over.
    world.close_all();
    // What a big job has begun on its desktop goes with us, and so do those that are on their way out: nobody else ends them. Without names that hold on to them it is quick.
    drop(machine);
    wf_office::end_all();
}

fn picture(w: &World) -> Option<Vec<u8>> {
    let p = w.screen.picture(wf_eyes::Shot { of: wf_eyes::Part::Front, longest: Some(1152), numbers: true, format: wf_eyes::Format::Jpeg(74) }, &wf_base::stop::Stop::new()).ok()?;
    let b = p.bytes.clone();
    w.saw(p);
    Some(b)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::pretend::Pretend;
    use std::time::Instant;
    /// The lines come one after the other and the end only when the app goes, as on a pipe.
    struct Lines(Receiver<String>);
    impl std::io::Read for Lines { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { let Ok(l) = self.0.recv() else { return Ok(0) }; b[..l.len()].copy_from_slice(l.as_bytes()); Ok(l.len()) } }

    /// One request that does this, and then the app goes: with a word, or just so. What was told until the worker came back, and how long that took.
    fn goes(name: &str, script: &str, says: &[ToWorker], is_waited_for: bool) -> (std::path::PathBuf, Vec<FromWorker>, Duration) { goes_after(&[], name, script, says, is_waited_for) }
    /// The same, when this was said before it.
    fn goes_after(before: &[ToWorker], name: &str, script: &str, says: &[ToWorker], is_waited_for: bool) -> (std::path::PathBuf, Vec<FromWorker>, Duration) {
        let folder = std::env::temp_dir().join(format!("wf-worker-{}-{name}", std::process::id()));
        std::fs::create_dir_all(folder.join("work")).unwrap();
        let (say, lines) = channel::<String>();
        let (tell, told) = channel::<FromWorker>();
        let f = folder.clone();
        let worker = std::thread::spawn(move || attend(BufReader::new(Lines(lines)), move |answers, sure| World::new(Setup { screen: Box::new(Pretend::new()), tell: Box::new(move |m| { let _ = tell.send(m); }), answers, sure, undo_folder: f.join("undo"), web_folder: f.join("web") })));
        let send = |m: &ToWorker| say.send(m.line() + "\n").unwrap();
        let given = Given { talk: "t".into(), request: "r1".into(), said: "x".into(), title: "x".into(), who: "person".into(), mode: "fullLive".into(), folder: folder.join("work").display().to_string(), ..Given::default() };
        for m in before { send(m); }
        send(&ToWorker::Begin { id: 1, given }); send(&ToWorker::Piece { id: 1, text: script.into() }); send(&ToWorker::End { id: 1 });
        let mut heard = Vec::new();
        while let Ok(m) = told.recv_timeout(Duration::from_secs(20)) { if let FromWorker::Ask { n, .. } = &m { send(&ToWorker::Answer { n: *n, with: Json::Str("yes".into()) }); } let is = if is_waited_for { matches!(m, FromWorker::Over { .. }) } else { matches!(m, FromWorker::Keeping { .. }) }; heard.push(m); if is { break; } }
        let since = Instant::now();
        for m in says { send(m); }
        drop(say);
        assert!(worker.join().unwrap());
        let took = since.elapsed();
        // Only what was told before it came back: after that the process is gone.
        heard.extend(told.try_iter());
        (folder, heard, took)
    }
    fn is_written(folder: &std::path::Path, heard: &[FromWorker]) -> bool {
        let id = heard.iter().find_map(|m| if let FromWorker::Kept { id, changes: 1.., .. } = m { id.clone() } else { None });
        let is = id.is_some_and(|id| folder.join("undo").join(id).join("undo.json").exists());
        let _ = std::fs::remove_dir_all(folder);
        is
    }
    #[test]
    fn what_was_done_is_written_down_before_the_worker_goes() {
        let (folder, heard, _) = goes("close", "write(\"a.txt\", \"x\")", &[ToWorker::Close { request: "r1".into() }, ToWorker::Quit], true);
        assert!(is_written(&folder, &heard), "{heard:?}");
        // Gone without a word.
        let (folder, heard, _) = goes("eof", "write(\"a.txt\", \"x\")", &[], true);
        assert!(is_written(&folder, &heard), "{heard:?}");
    }
    #[test]
    fn nothing_is_told_of_the_computer_when_they_have_switched_that_off() {
        let all = |tells| {
            let (folder, heard, _) = goes_after(&[ToWorker::Settings { private: Json::Null, own: vec![], language: "en".into(), tells }], &format!("facts-{tells}"), "facts(\"disks\")", &[], true);
            let _ = std::fs::remove_dir_all(folder);
            heard.iter().filter_map(|m| if let FromWorker::Over { parts, .. } = m { Some(format!("{parts:?}")) } else { None }).collect::<String>()
        };
        assert!(all(true).contains("freeGB") && !all(true).contains("switched off"));
        let t = all(false);
        assert!(t.contains("is switched off") && !t.contains("freeGB") && !t.contains("C:"), "{t}");
    }
    #[test]
    fn a_script_in_the_middle_goes_no_further_when_the_app_has_gone() {
        let (folder, heard, took) = goes("middle", "write(\"a.txt\", \"x\"); sleep(8); write(\"b.txt\", \"x\")", &[ToWorker::Quit], false);
        assert!(!folder.join("work").join("b.txt").exists() && took < Duration::from_secs(7), "{took:?}");
        assert!(is_written(&folder, &heard), "{heard:?}");
    }
    /// A big job's own worker, told to go: what it had started on its desktop goes before it does, and nobody has to end it.
    #[test]
    fn what_a_job_has_started_goes_with_its_worker() {
        use crate::office_tests::{alone, aside, gone, sweep};
        const EXCEL: &str = "EXCEL.EXE";
        let Some(_one) = alone(&[EXCEL]) else { return };
        let (say, lines) = channel::<String>();
        let (tell, told) = channel::<FromWorker>();
        let folder = std::env::temp_dir().join(format!("wf-worker-{}-office", std::process::id()));
        std::fs::create_dir_all(folder.join("work")).unwrap();
        let f = folder.clone();
        let worker = std::thread::spawn(move || attend(BufReader::new(Lines(lines)), move |answers, sure| { aside(); World::new(Setup { screen: Box::new(Pretend::new()), tell: Box::new(move |m| { let _ = tell.send(m); }), answers, sure, undo_folder: f.join("undo"), web_folder: f.join("web") }) }));
        let send = |m: &ToWorker| say.send(m.line() + "\n").unwrap();
        let given = Given { talk: "t".into(), request: "r1".into(), said: "add it up".into(), title: "x".into(), who: "job".into(), mode: "fullLive".into(), folder: folder.join("work").display().to_string(), ..Given::default() };
        send(&ToWorker::Begin { id: 1, given }); send(&ToWorker::Piece { id: 1, text: "const app = com('Excel.Application'); const d = app.Workbooks.Add(); d.ActiveSheet.Range('A1').Value2 = 5; 'made'".into() }); send(&ToWorker::End { id: 1 });
        let heard: Vec<FromWorker> = std::iter::from_fn(|| told.recv_timeout(Duration::from_secs(60)).ok()).take_while(|m| !matches!(m, FromWorker::Over { .. })).collect();
        send(&ToWorker::Close { request: "r1".into() });
        send(&ToWorker::Quit);
        let since = Instant::now();
        drop(say);
        assert!(worker.join().unwrap());
        let (took, is_gone) = (since.elapsed(), !crate::office_tests::runs(EXCEL));
        if !is_gone { let _ = std::thread::spawn(|| { aside(); sweep(EXCEL); }).join(); gone(EXCEL, 20); }
        let _ = std::fs::remove_dir_all(&folder);
        // The app waits ten seconds for it.
        assert!(is_gone && took < Duration::from_secs(9), "{took:?} {heard:?}");
        eprintln!("the worker went after {took:?}");
    }

    /// A worker as the app has it, on a desktop of our own. Every question is answered with yes.
    pub struct Works { say: Sender<String>, told: Receiver<FromWorker>, pub folder: PathBuf, thread: std::thread::JoinHandle<bool> }
    impl Works {
        pub fn new(name: &str) -> Works {
            let folder = std::env::temp_dir().join(format!("wf-worker-{}-{name}", std::process::id()));
            std::fs::create_dir_all(folder.join("work")).unwrap();
            let ((say, lines), (tell, told), f) = (channel::<String>(), channel::<FromWorker>(), folder.clone());
            let thread = std::thread::spawn(move || attend(BufReader::new(Lines(lines)), move |answers, sure| { crate::office_tests::aside(); World::new(Setup { screen: Box::new(Pretend::new()), tell: Box::new(move |m| { let _ = tell.send(m); }), answers, sure, undo_folder: f.join("undo"), web_folder: f.join("web") }) }));
            Works { say, told, folder, thread }
        }
        fn send(&self, m: &ToWorker) { self.say.send(m.line() + "\n").unwrap(); }
        fn runs(&self, id: u64, request: &str, stop: &str, script: String) {
            let given = Given { talk: "t".into(), request: request.into(), said: "make a table of it".into(), title: "x".into(), who: "person".into(), mode: "fullLive".into(), stop: stop.into(), folder: self.folder.join("work").display().to_string(), ..Given::default() };
            self.send(&ToWorker::Begin { id, given }); self.send(&ToWorker::Piece { id, text: script }); self.send(&ToWorker::End { id });
        }
        /// What it says until this script is over.
        fn over(&self, id: u64) -> String {
            let mut all = String::new();
            loop {
                let m = self.told.recv_timeout(Duration::from_secs(100)).expect("it says nothing more");
                if let FromWorker::Ask { n, .. } = &m { self.send(&ToWorker::Answer { n: *n, with: Json::Str("yes".into()) }); }
                all.push_str(&format!("{m:?}\n"));
                if matches!(m, FromWorker::Over { id: i, .. } if i == id) { return all; }
            }
        }
        /// This one is stopped inside of its long call, which comes after it has written down that it gets there, and the request is closed as the app does it. How long it
        /// took until it was over, and until the next one was.
        pub fn is_stopped(&self, script: String) -> (Duration, Duration) {
            let name = format!("wf-worker-stop-{}-{:?}", std::process::id(), Instant::now()).replace(['{', '}', ' ', ':', ','], "");
            let stop = wf_base::stop::Stop::named(&name);
            self.runs(1, "r1", &name, script);
            let (mark, from) = (self.folder.join("work").join("begun.txt"), Instant::now());
            while !mark.exists() { assert!(from.elapsed() < Duration::from_secs(90), "{:?}", self.told.try_iter().collect::<Vec<_>>()); for m in self.told.try_iter() { if let FromWorker::Ask { n, .. } = &m { self.send(&ToWorker::Answer { n: *n, with: Json::Str("yes".into()) }); } } std::thread::sleep(Duration::from_millis(20)); }
            std::thread::sleep(Duration::from_millis(1500));
            // It will be shown, and nothing may appear before the person: on another desktop than this one it goes instead.
            if std::panic::catch_unwind(|| crate::office_tests::is_here(crate::office_tests::WORD)).is_err() {
                self.over(1);
                self.runs(2, "r1", "", "d.Saved = true; app.Quit(0)".into());
                panic!("it came up on another desktop, and was told to go: {}", self.over(2));
            }
            stop.set();
            let at = Instant::now();
            self.send(&ToWorker::Close { request: "r1".into() });
            let heard = self.over(1);
            let over = at.elapsed();
            self.runs(2, "r2", "", "1 + 1".into());
            self.over(2);
            eprintln!("over {over:?} after the stop, and the next one {:?} after that: {heard}", at.elapsed() - over);
            (over, at.elapsed() - over)
        }
        pub fn ends(self) { self.send(&ToWorker::Quit); drop(self.say); assert!(self.thread.join().unwrap()); let _ = std::fs::remove_dir_all(&self.folder); }
    }
}
