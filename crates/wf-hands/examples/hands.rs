//! Real jobs done with these hands, on a computer nobody is working at. Each act says how long it took and what was seen of it, and `is` reads
//! afterwards, in another way, whether it is true.
//!
//!     hands <file with jobs> [name of a job …]
//!
//! A job begins with a line "# name". Then one act a line: `open notepad`, `write some text`, `set Volume = 40`, `click Save | in=Save as, nth=2`.
//! `{here}` is the folder the file with jobs lies in. Whatever was opened is closed at the end of its job.
//!
//! Only for a computer nobody is working at. A job acts on windows and files it has made itself: it ends when its window does not come, and what
//! names nothing (`keys`, `write`) is left out as soon as something before it went wrong. Write no job that deletes or saves by such an act.
//! The jobs of this folder: put hands.exe, jobs.txt, form.html and wpf.ps1 in one folder there, and run `hands.exe jobs.txt`.
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_eyes::{Eyes, Kind, Private, Scene, Size, WinId};
use wf_hands::*;

struct Job { hands: Hands, eyes: Eyes, own: RefCell<Vec<WinId>>, there: Vec<WinId>, now: Cell<Option<WinId>>, before: RefCell<Vec<Before>>, times: RefCell<Vec<f64>>, lies: Cell<u32>, wrong: Cell<u32>, /** Something did not go as it should, so nobody can say where the keyboard is. */ lost: Cell<bool>, /** Its window never came. */ over: Cell<bool> }
/// The folder a program lies in, in small letters.
fn folder_of(pid: u32) -> Option<String> {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let p = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let r = unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n) };
    let _ = unsafe { CloseHandle(p) };
    r.ok()?;
    String::from_utf16_lossy(b.get(..n as usize)?).to_lowercase().rsplit_once('\\').map(|f| f.0.to_string())
}
fn ms(t: Instant) -> f64 { (t.elapsed().as_secs_f64() * 10000.0).round() / 10.0 }

/// What stands after " | ": how it is looked for and how it is done.
#[derive(Default)]
struct Extra { look: Look, once: bool, real: bool, enter: bool, clear: bool, with: Vec<String>, hold: u32, stop_after: Option<u64>, expect: Option<String>, front: bool }
fn extra(line: &str, window: Option<WinId>) -> (String, Extra) {
    let (act, more) = line.split_once(" | ").unwrap_or((line, ""));
    let mut e = Extra { look: Look { window, patience: Duration::from_millis(5000), ..Look::default() }, ..Extra::default() };
    for part in more.split(", ").filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        match k.trim() {
            "in" => e.look.inside = Some(v.into()), "nth" => e.look.nth = v.parse().ok(), "wait" => e.look.patience = Duration::from_millis(v.parse().unwrap_or(0)), "any" => e.look.any = true, "kind" => e.look.kind = kind(v),
            "front" => { e.look.window = None; e.front = true } "once" => e.once = true, "real" => e.real = true, "enter" => e.enter = true, "clear" => e.clear = true, "with" => e.with = v.split('+').map(String::from).collect(), "hold" => e.hold = v.parse().unwrap_or(0),
            "stop" => e.stop_after = v.parse().ok(), "expect" => e.expect = Some(v.into()), k => println!("      unknown: {k}"),
        }
    }
    (act.trim().into(), e)
}
fn kind(v: &str) -> Option<Kind> { use Kind::*; [Button, Link, Field, Tick, Radio, Switch, Combo, List, ListItem, Tree, TreeItem, Table, Row, Cell, Menu, MenuItem, Tab, Slider, Spinner, Date, Text, Document, Group, Pane, Picture].into_iter().find(|k| k.name().eq_ignore_ascii_case(v) || format!("{k:?}").eq_ignore_ascii_case(v)) }
fn target(name: &str) -> Target {
    if let Some(n) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')).and_then(|n| n.parse().ok()) { return Target::Number(n); }
    if let Some((x, y)) = name.strip_prefix('@').and_then(|p| p.split_once(',')) && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse()) { return Target::Place(x, y); }
    Target::Name(name.into())
}

impl Job {
    fn window(&self) -> Option<WinId> { self.now.get().filter(|id| self.eyes.window(*id).is_some()) }
    /// A place that is given as a part of the window.
    fn on_screen(&self, p: &str) -> Option<(i32, i32)> {
        let r = self.window().and_then(|w| self.eyes.window(w))?.rect;
        let (x, y) = p.split_once(',')?;
        Some((r.x + (x.trim().parse::<f64>().ok()? * r.w as f64) as i32, r.y + (y.trim().parse::<f64>().ok()? * r.h as f64) as i32))
    }
    fn scene(&self) -> Option<std::sync::Arc<Scene>> { self.eyes.scene(self.window().or_else(|| self.eyes.front().map(|w| w.id))?, Duration::from_millis(5000), &Stop::new()).ok() }

    fn act(&self, line: &str) {
        let (act, e) = extra(line, self.window());
        let (verb, rest) = act.split_once(' ').unwrap_or((&act, ""));
        // Without its window a job has nothing to act on, and it must not act on somebody else's.
        if self.over.get() { println!("   left out: {line}"); return; }
        // What names nothing goes to wherever the keyboard is: Delete in a wrong window takes away what is not ours.
        if matches!(verb, "keys" | "write" | "draw") || e.front {
            let is_ours = |id: WinId| self.now.get() == Some(id) || self.own.borrow().contains(&id);
            let why = if self.lost.get() { Some("what came before it did not go as it should") } else if self.window().is_none() { Some("the job has no window") } else if verb != "keys" && verb != "draw" && !self.eyes.front().is_some_and(|f| is_ours(f.id) || f.owner.is_some_and(is_ours)) { Some("another window is in front") } else { None };
            if let Some(why) = why { self.wrong.set(self.wrong.get() + 1); println!("!! left out, since {why}: {line}"); return; }
        }
        let rest = rest.replace("\\n", "\n");
        let stop = Stop::new();
        let set_at = std::sync::Arc::new(std::sync::Mutex::new(None));
        if let Some(after) = e.stop_after { let (s, at) = (stop.clone(), set_at.clone()); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(after)); *at.lock().unwrap() = Some(Instant::now()); s.set(); }); }
        let t = Instant::now();
        let r = self.go(verb, &rest, &e, &stop, t);
        let took = ms(t);
        let late = set_at.lock().unwrap().map(ms);
        let Some(r) = r else { return };
        let timed = !matches!(verb, "read" | "rest" | "is" | "windows" | "find" | "focus");
        if timed { self.times.borrow_mut().push(took); }
        let (seen, what) = match &r { Ok(d) => (format!("{:?}", d.seen), d.what.clone()), Err(t) => (format!("ERROR {:?}", t.kind), t.why.clone()) };
        // Where nothing is to come of it, not to know is honest, and Yes is not true. The words of an answer count only when it is not one of these.
        let as_wanted = match e.expect.as_deref() { None => seen == "Yes" || seen == "Unknown", Some("Nothing") => seen == "Nothing" || seen == "Unknown", Some(x @ ("Yes" | "Unknown")) => seen == x, Some(x) => seen.contains(x) || what.contains(x) };
        if !as_wanted { self.wrong.set(self.wrong.get() + 1); }
        if verb == "open" && !as_wanted { self.over.set(true); }
        // Found again by a name of its own, or lost from here on.
        self.lost.set(!as_wanted || self.lost.get() && !matches!(verb, "into" | "click" | "open"));
        println!("{} {took:>7.1} ms  {:<9} {line}\n                      -> {}{}", if as_wanted { "  " } else { "!!" }, seen, what.replace('\n', " / ").chars().take(700).collect::<String>(), late.map_or(String::new(), |l| format!("  (back {l} ms after the stop)")));
        if std::env::var_os("WF_CHANGES").is_some() && let Ok(d) = &r { let c = &d.change; println!("              menu {} title {} focus {} controls {} picture {:.4} {:?} first {:?} calm {:?} blind {}", c.menu, c.title.is_some(), c.focus_moved, c.controls, c.picture, c.place, c.first, c.calm, c.blind); }
        if let Ok(d) = r && let Some(b) = d.before { self.before.borrow_mut().push(b); }
        // What still counts as known is asked for once more, one by one.
        if std::env::var_os("WF_KNOWN").is_some() && timed {
            std::thread::sleep(Duration::from_millis(150));
            match self.hands.known() {
                None => println!("              nothing is known any longer"),
                Some(s) => for (c, now) in s.controls.iter().filter_map(|c| Some((c, self.eyes.again(c)?))).filter(|(c, n)| n.kind == c.kind && (n.value != c.value || n.state.ticked != c.state.ticked || n.state.chosen != c.state.chosen || n.state.open != c.state.open || n.name != c.name)) {
                    println!("!!            NOT TRUE ANY LONGER: {} '{}' {:?} {:?} {:?}, now '{}' {:?} {:?} {:?}", c.kind.name(), c.name, c.value, c.state.ticked, c.state.chosen, now.name, now.value, now.state.ticked, now.state.chosen);
                },
            }
        }
    }

    fn go(&self, verb: &str, rest: &str, e: &Extra, stop: &Stop, t: Instant) -> Option<Result<Done, Trouble>> {
        let h = &self.hands;
        let find = |name: &str| {
            if let Some(p) = name.strip_prefix('%').and_then(|p| self.on_screen(p)) { return h.find(&Target::Place(p.0, p.1), &e.look, stop); }
            h.find(&target(name), &e.look, stop).inspect(|_| if ms(t) > 40.0 { println!("              found after {} ms", ms(t)) })
        };
        let said = |what: String| Done { seen: Seen::Yes, what, change: Default::default(), before: None };
        Some(match verb {
            "open" => {
                let is = h.what_is(rest);
                let named = ms(t);
                let Some(o) = is.first() else { return Some(Err(Trouble { kind: Snag::NotThere, why: "nothing is called that".into() })) };
                h.open(o, stop).map(|(d, w)| {
                    if let Some(w) = w { if !self.there.contains(&w.id) && !self.own.borrow().contains(&w.id) { self.own.borrow_mut().push(w.id); } self.now.set(Some(w.id)); println!("              name in {named} ms; '{}' {}x{}{}", w.title, w.rect.w, w.rect.h, if self.there.contains(&w.id) { ", which was open before" } else { "" }); }
                    d
                })
            }
            // A program with what it is started with, "a.exe|--this|--that": for what the jobs need around them, not an act of the hands.
            "start" => {
                let before: Vec<WinId> = self.eyes.windows().iter().map(|w| w.id).collect();
                let mut p = rest.split('|');
                // Its own window: of the same program, or with the name of the file it was given in the title.
                let shown = rest.rsplit(['|', '\\']).next().filter(|l| rest.contains('|') && l.contains('.')).map(|l| l.rsplit_once('.').map_or(l, |l| l.0).to_string());
                let folder = rest.split('|').next().and_then(|p| p.to_lowercase().rsplit_once('\\').map(|f| f.0.to_string()));
                let null = std::process::Stdio::null;
                if let Err(e) = std::process::Command::new(p.next()?).args(p).stdin(null()).stdout(null()).stderr(null()).spawn() { println!("!!   not started: {e}"); self.wrong.set(self.wrong.get() + 1); self.over.set(true); return None; }
                let w = Stop::new().until(Duration::from_secs(30), || self.eyes.windows().into_iter().find(|w| !before.contains(&w.id) && (folder.is_some() && folder_of(w.pid) == folder || shown.as_ref().is_some_and(|s| w.title.contains(s.as_str())))));
                std::thread::sleep(Duration::from_millis(1500));
                if let Some(w) = w { println!("      started: '{}' after {} ms", w.title, ms(t)); self.own.borrow_mut().push(w.id); self.now.set(Some(w.id)); } else { println!("!!   no window of it came: the job ends here"); self.wrong.set(self.wrong.get() + 1); self.over.set(true); }
                return None;
            }
            // Its own windows that have come since are part of the job.
            // One that is open already, by a part of its title: "use Notepad".
            "use" => { let w = self.eyes.windows().into_iter().find(|w| w.title.contains(rest)); println!("      using {:?}", w.as_ref().map(|w| &w.title)); self.over.set(w.is_none()); self.now.set(w.map(|w| w.id)); return None; }
            "front" => { let w = self.eyes.front()?; if !self.there.contains(&w.id) { self.own.borrow_mut().push(w.id); self.now.set(Some(w.id)); } Ok(said(format!("now in '{}'", w.title))) }
            "click" | "double" | "right" | "triple" | "middle" => find(rest).and_then(|f| h.click(&f, &Click { button: match verb { "right" => Button::Right, "middle" => Button::Middle, _ => Button::Left }, times: match verb { "double" => 2, "triple" => 3, _ => 1 }, with: e.with.clone(), hold: e.hold, at: None, real: e.real, once: e.once }, stop)),
            "write" => h.write(rest, None, &Write { clear: e.clear, enter: e.enter }, stop),
            "into" => { let (name, text) = rest.split_once(" = ").unwrap_or((rest, "")); find(name).and_then(|f| h.write(text, Some(&f), &Write { clear: e.clear, enter: e.enter }, stop)) }
            "set" => { let (name, v) = rest.split_once(" = ").unwrap_or((rest, "")); find(name).and_then(|f| h.set(&f, v, &Set { enter: e.enter, once: e.once }, stop)) }
            "keys" => h.keys(&Keys { keys: rest.into(), times: 1, window: self.window().filter(|w| self.eyes.front().is_none_or(|f| f.id != *w && f.owner != Some(*w))) }, stop),
            "hover" => find(rest).and_then(|f| h.hover(&f, stop)),
            "scroll" => { let mut p = rest.splitn(3, ' '); let way = match p.next() { Some("up") => Way::Up, Some("left") => Way::Left, Some("right") => Way::Right, Some("start") => Way::Start, Some("end") => Way::End, _ => Way::Down }; let n = p.next().and_then(|n| n.parse().ok()).unwrap_or(0.0); let f = match p.next() { Some(n) => match find(n) { Ok(f) => Some(f), Err(t) => return Some(Err(t)) }, None => None }; h.scroll(f.as_ref(), way, n, stop) }
            "drag" => { let (a, b) = rest.split_once(" -> ")?; find(a).and_then(|a| find(b).and_then(|b| h.drag(&a, &b, stop))) }
            "draw" => { let v: Vec<(i32, i32)> = rest.split(' ').filter_map(|p| self.on_screen(p)).collect(); h.draw(&v, stop) }
            "place" => { let p = match rest { "left" => Place::Left, "right" => Place::Right, "max" => Place::Max, "min" => Place::Min, "usual" => Place::Usual, "top left" => Place::TopLeft, "middle" => Place::Middle, _ => { let v: Vec<i32> = rest.split(',').filter_map(|n| n.trim().parse().ok()).collect(); let [x, y, w, h] = v[..] else { println!("      no such place"); return None }; Place::At(wf_eyes::Rect::new(x, y, w, h)) } }; h.place(self.window()?, p, stop) }
            "forward" => h.bring_forward(self.window()?, stop),
            "close" => h.close(self.window()?, stop),
            "back" => { let b = self.before.borrow_mut().pop()?; h.put_back(&b, stop) }
            "copied" => { let c = h.clipboard().unwrap_or_default(); if c != rest { self.lies.set(self.lies.get() + 1); println!("!!   the clipboard holds {:?}, not {rest:?}", c.chars().take(100).collect::<String>()); } return None; }
            // A file of its own for a job: "file name.txt = what is in it".
            "file" => { let (p, text) = rest.split_once(" = ").unwrap_or((rest, "")); if let Err(e) = std::fs::write(p, text) { println!("!!   no file {p}: {e}"); self.over.set(true); } return None; }
            "copy" => h.put_on_clipboard(rest).map(|_| said("put on the clipboard".into())),
            "find" => find(rest).map(|f| said(format!("{:?} '{}' = {:?} at {:?}, around: {}", f.control.as_ref().map(|c| c.kind), f.control.as_ref().map(|c| c.name.clone()).unwrap_or_default(), f.control.as_ref().and_then(|c| c.value.clone()), f.at, f.around.chars().take(120).collect::<String>()))),
            "focus" => { let c = self.eyes.focus(); println!("      the keyboard is in {:?}", c.map(|c| (c.kind, c.name, c.value, c.made_by, c.class))); return None; }
            // Read anew by the eyes alone: its value or its state, or for "window" its title. "~" is only a part of it.
            "is" => {
                let (name, want) = rest.split_once(" = ").unwrap_or((rest, ""));
                let is = if name == "window" { self.window().and_then(|w| self.eyes.window(w)).map(|w| w.title) } else {
                    let mut look = Look { any: true, patience: Duration::ZERO, ..e.look.clone() };
                    look.window = self.window();
                    h.find(&target(name), &look, stop).ok().and_then(|f| f.control).map(|c| c.state.ticked.map(|t| format!("{t:?}")).or(c.value.clone().filter(|v| !v.is_empty())).or(c.state.chosen.map(|c| if c { "chosen".into() } else { "not chosen".into() })).or(c.range.map(|r| r.2.to_string())).unwrap_or_default())
                };
                let fits = is.as_ref().is_some_and(|v| { let v = v.replace("\r\n", "\n").replace('\r', "\n"); match want.strip_prefix('~') { Some(p) => v.contains(p), None => v.trim() == want.trim() } });
                if !fits { self.lies.set(self.lies.get() + 1); if name == "window" { self.lost.set(true); } }
                println!("{} {name} is {:?}{}", if fits { "     =" } else { "!!   NOT AS IT SHOULD BE:" }, is.map(|v| v.chars().take(160).collect::<String>()), if fits { "" } else { want });
                return None;
            }
            // Something in the window has these words in it. For a page: what its own program has heard.
            "says" => {
                let find = || self.scene().is_some_and(|s| s.controls.iter().any(|c| c.name.contains(rest) || c.value.as_deref().is_some_and(|v| v.contains(rest))));
                let ok = find() || { std::thread::sleep(Duration::from_millis(300)); find() };
                if !ok { self.lies.set(self.lies.get() + 1); }
                println!("{} it says {rest}", if ok { "     =" } else { "!!   IT DOES NOT SAY SO:" });
                if !ok && let Some(s) = self.scene() && let Some((w, _)) = rest.split_once([' ', '=']) { for c in s.controls.iter().filter(|c| c.name.contains(w)).take(3) { println!("        but: {}", c.name.chars().take(600).collect::<String>()); } }
                return None;
            }
            "read" => { let t = Instant::now(); if let Some(s) = self.scene() { println!("      read in {} ms", ms(t)); for l in s.told(rest.parse().unwrap_or(6000)).lines() { println!("      . {l}"); } } return None; }
            "windows" => { for w in self.eyes.windows() { println!("      . {} '{}' {} {:?}{}", w.id, w.title, w.app, w.size, if w.is_front { " front" } else { "" }); } return None; }
            "rest" => { std::thread::sleep(Duration::from_millis(rest.parse().unwrap_or(200))); return None; }
            "say" => { println!("      {rest}"); return None; }
            _ => { println!("      no such act: {verb}"); return None; }
        })
    }

    /// What it has opened, and nothing else, is taken away again.
    fn end(&self) {
        let stop = Stop::new();
        for id in self.own.borrow().iter().rev() {
            for _ in 0..3 {
                let Some(w) = self.eyes.windows().into_iter().find(|w| w.id == *id) else { break };
                if w.size == Size::Minimised { let _ = self.hands.place(*id, Place::Usual, &stop); }
                match self.hands.close(*id, &stop) { Ok(d) if d.seen == Seen::Yes => break, r => println!("      closing: {:?}", r.map(|d| (d.seen, d.what)).map_err(|t| t.why)) }
                // It asks whether to keep what was written.
                let look = Look { window: Some(*id), patience: Duration::from_millis(400), ..Look::default() };
                for no in ["Don't save", "Don\u{2019}t Save", "Don't Save", "No"] { if let Ok(f) = self.hands.find(&Target::Name(no.into()), &look, &stop) { let _ = self.hands.click(&f, &Click::default(), &stop); break; } }
                std::thread::sleep(Duration::from_millis(300));
            }
            if let Some(w) = self.eyes.windows().into_iter().find(|w| w.id == *id) { println!("      still open: '{}'", w.title); }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(file) = args.next() else { eprintln!("hands <file with jobs> [name of a job …]"); return };
    let only: Vec<String> = args.collect();
    let text = match std::fs::read_to_string(&file) { Ok(t) => t, Err(e) => { eprintln!("{file}: {e}"); return } };
    let here = std::fs::canonicalize(&file).ok().and_then(|p| p.parent().map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())).unwrap_or_default();
    let text = text.replace("{here}", &here);
    let eyes = Eyes::open(Private::default());
    let guard = Guard::start(&format!("hands-{}", std::process::id()), Shortcuts::default(), Box::new(|h| if matches!(h, Hand::TookOver | Hand::Stop) { println!("      (the person: {h:?})") }));
    let hands = Hands::new(eyes.clone(), guard.clone());
    std::thread::sleep(Duration::from_millis(1200));
    let mut jobs: Vec<(String, Vec<&str>)> = Vec::new();
    for l in text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with("//")) { if let Some(n) = l.strip_prefix("# ") { jobs.push((n.into(), Vec::new())); } else if let Some(j) = jobs.last_mut() { j.1.push(l); } }
    let (mut all, mut lies, mut wrong) = (Vec::new(), 0, 0);
    for (name, acts) in jobs.iter().filter(|j| only.is_empty() || only.iter().any(|o| j.0.starts_with(o.as_str()))) {
        println!("== {name}");
        // As in the product: every job has the hands for itself, and one stop for all of it.
        let job = Job { hands: hands.clone(), eyes: eyes.clone(), own: RefCell::default(), there: eyes.windows().iter().map(|w| w.id).collect(), now: Cell::new(None), before: RefCell::default(), times: RefCell::default(), lies: Cell::new(0), wrong: Cell::new(0), lost: Cell::new(false), over: Cell::new(false) };
        let acting = guard.acting(Stop::new());
        for a in acts { job.act(a); }
        drop(acting);
        job.end();
        let mut t = job.times.borrow().clone();
        t.sort_by(f64::total_cmp);
        println!("   {name}: {} acts, median {} ms, longest {} ms, not as wanted {}, untrue {}", t.len(), t.get(t.len() / 2).copied().unwrap_or(0.0), t.last().copied().unwrap_or(0.0), job.wrong.get(), job.lies.get());
        all.extend(t); lies += job.lies.get(); wrong += job.wrong.get();
    }
    all.sort_by(f64::total_cmp);
    println!("all: {} acts, median {} ms, nine of ten under {} ms, not as wanted {wrong}, untrue {lies}", all.len(), all.get(all.len() / 2).copied().unwrap_or(0.0), all.get(all.len() * 9 / 10).copied().unwrap_or(0.0));
}
