//! Switches of a program that a script turns for its work, and that stand as they stood when it is over: a program of the person's that asks nothing any more, shows
//! nothing and takes no key is broken to them, and nobody would know why.
use crate::com::Reach;
use crate::thing::Thing;
use crate::{Any, busy, start};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

const ALL: [&str; 6] = ["DisplayAlerts", "ScreenUpdating", "EnableEvents", "Interactive", "Visible", "Calculation"];

/// How one stood.
#[derive(Clone, Copy, PartialEq)]
enum Was { Is(bool), Num(f64) }
impl From<Was> for Any { fn from(w: Was) -> Any { match w { Was::Is(b) => Any::Bool(b), Was::Num(n) => Any::Num(n) } } }

/// One that was turned. The way to its program is made while that answers.
struct One { app: Thing, reach: Option<Reach>, name: &'static str, was: Was }

/// Those that are still to be put back, by the process of their program: it took no orders when the script was over, and a thread of its own goes on asking.
type Owed = Vec<(u32, &'static str, Was)>;
static OWED: Mutex<Owed> = Mutex::new(Vec::new());
fn owed() -> MutexGuard<'static, Owed> { OWED.lock().unwrap_or_else(|e| e.into_inner()) }
pub(crate) fn is_owing() -> bool { !owed().is_empty() }
/// Takes it off the list.
fn paid(pid: u32, name: &str) -> Option<Was> { let mut all = owed(); all.iter().position(|o| o.0 == pid && o.1 == name).map(|i| all.remove(i).2) }

/// What each was before it was turned for the first time.
#[derive(Default)]
pub struct Switches(Vec<One>);
impl Switches {
    fn named(member: &str) -> Option<&'static str> { ALL.into_iter().find(|s| s.eq_ignore_ascii_case(member.trim())) }
    /// Whether something called so is one, when it is the program itself that has it.
    pub fn has(member: &str) -> bool { Switches::named(member).is_some() }
    /// Before this is set.
    pub fn note(&mut self, t: &Thing, member: &str) {
        let Some(name) = Switches::named(member).filter(|_| t.has("Quit")) else { return };
        if self.0.iter().any(|s| s.name == name && (s.app.is(t) || t.pid() != 0 && s.app.pid() == t.pid())) { return; }
        let was = match t.get(name) { Ok(Any::Bool(b)) => Was::Is(b), Ok(Any::Num(n)) => Was::Num(n), _ => return };
        // The script before this one has turned it, and it was not put back yet: as the person had it is how it stood before that, and from here on this one sees to it.
        let theirs = Some(t.pid()).filter(|p| *p != 0).and_then(|p| paid(p, name));
        // One of ours that is shown is meant to be seen from then on, and so is one that somebody else had hidden.
        if theirs.is_none() && name == "Visible" && (start::is_begun(t) || matches!(was, Was::Is(false) | Was::Num(0.0))) { return; }
        self.0.push(One { app: t.clone(), reach: Reach::to(t), name, was: theirs.unwrap_or(was) });
    }
    /// After a script, also one that broke or was stopped. How formulas are worked out stays as it was told when it came to its end (`is_well`): a person may have
    /// asked for just that. In a program that we began the rest of the request goes on as it was, until all of it `is_over`: then it may be the person's.
    pub fn put_back(&mut self, is_well: bool, is_over: bool) {
        if is_well { self.0.retain(|s| s.name != "Calculation"); }
        if self.0.is_empty() { return; }
        let (stay, mut go): (Vec<One>, Vec<One>) = std::mem::take(&mut self.0).into_iter().partition(|s| !is_over && start::is_begun(&s.app));
        self.0 = stay;
        // One that is gone, or says no to it, needs nothing. Who takes no orders just now is not waited for: whoever said stop gets an answer at once.
        busy::within(Duration::from_millis(250), || go.retain(|s| s.app.set(s.name, s.was.into()).is_err() && busy::is_stopped()));
        let late: Vec<(Reach, u32, &'static str, Was)> = go.into_iter().filter_map(|s| Some((s.reach?, s.app.pid(), s.name, s.was))).collect();
        if !late.is_empty() { later(late); }
    }
}

/// Asks until each of them is as it was, for as long as their program is there.
fn later(mut all: Vec<(Reach, u32, &'static str, Was)>) {
    let add = all.iter().map(|l| (l.1, l.2, l.3)).collect::<Owed>();
    owed().extend(add.iter().copied());
    let begun = std::thread::Builder::new().name("office-switch".into()).spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let from = Instant::now();
        loop {
            // One that is off the list has a script to see to it.
            all.retain(|(reach, pid, name, was)| owed().iter().any(|o| (o.0, o.1) == (*pid, *name)) && {
                // Done, or its program is gone or says no to it.
                let is_over = busy::within(Duration::from_secs(5), || reach.take().is_ok_and(|app| app.set(name, (*was).into()).is_ok()) || !busy::is_stopped());
                if is_over { paid(*pid, name); }
                !is_over
            });
            if all.is_empty() { return; }
            if from.elapsed() > start::AT_MOST { break; }
            std::thread::sleep(Duration::from_millis(200));
        }
        for (_, pid, name, _) in all { paid(pid, name); wf_base::log::note("office", format!("{name} could not be put back: its program does not answer")); }
    });
    if begun.is_err() { for (pid, name, _) in add { paid(pid, name); } }
}
