//! Opening: what is open already comes forward, what is not is started, and it is over the moment its window can be used.
//!
//! Measured on the old version: 95 % of the time of an opening was spent looking after the window was already there. So this looks often,
//! costs little each time, and stops at the first look that says yes.
use crate::aside::{Asked, Late, ask};
use crate::desk::{self, Did};
use crate::guard::{Guard, is_hidden};
use crate::input::trouble;
use crate::shell::{self, Item, Menu, NoStart, has_words};
use crate::win::*;
use crate::{Openable, Seen, Snag, Trouble};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_base::text::plain_name;
use wf_eyes::Size;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How one knows its window.
#[derive(Default)]
struct Marks { /** Its identity in the Start menu. */ id: String, /** Its .exe, in small letters. */ exe: String, /** What stands in the title when it is shown: the name of a file, plain. */ title: String, others: std::sync::Arc<Vec<Item>> }
impl Marks {
    /// None when nothing can be said, as for an address that goes to who knows which program.
    fn is(&self, h: HWND) -> Option<bool> {
        if self.id.is_empty() && self.exe.is_empty() { return None; }
        if !self.id.is_empty() && let Some(own) = identity(h) {
            if own.eq_ignore_ascii_case(&self.id) { return Some(true); }
            // Another line in the menu, though it may be the same program: LibreOffice Calc is not LibreOffice Writer, a web app is not the browser.
            if self.others.iter().any(|i| i.id.eq_ignore_ascii_case(&own)) { return Some(false); }
        }
        Some(!self.exe.is_empty() && exe(program(h)).is_some_and(|e| e == self.exe))
    }
}
/// True while Windows shows a screen of its own, where nobody but the person gets to: may this program change your computer, or the lock.
fn is_shut_out() -> bool {
    if is_hidden() { return false; }
    match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) } { Ok(d) => { let _ = unsafe { CloseDesktop(d) }; false } Err(_) => true }
}

/// The windows as they were before.
struct Desk { titles: HashMap<isize, String>, front: Option<HWND>, at: u64 }
impl Desk {
    fn now() -> Desk { Desk { titles: all().into_iter().filter(|h| is_real(*h)).map(|h| (id_of(h), title(h))).collect(), front: front(), at: clock() } }
    fn is_new(&self, h: HWND) -> bool { !self.titles.contains_key(&id_of(h)) }
    fn is_renamed(&self, h: HWND) -> bool { self.titles.get(&id_of(h)).is_some_and(|t| *t != title(h)) }
}

fn named(o: &Openable) -> String { match o { Openable::Program { name, .. } => name.clone(), Openable::File(p) | Openable::Folder(p) => p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()), Openable::Address(a) | Openable::Uri(a) => wf_base::text::one_line(a, 120), Openable::With { name, what, .. } => format!("{} in {name}", wf_base::text::one_line(what, 120)), Openable::Window(_, t) => t.clone() } }

fn marks(o: &Openable, menu: &Menu) -> Marks {
    let small = |p: &Path| p.to_string_lossy().to_lowercase();
    match o {
        Openable::Program { id, .. } => { let others = menu.items(Duration::MAX, Duration::from_secs(3)); Marks { exe: others.iter().find(|i| i.id.eq_ignore_ascii_case(id)).map(|i| i.target.clone()).filter(|t| t.ends_with(".exe")).unwrap_or_default(), id: id.clone(), others, ..Marks::default() } }
        Openable::File(p) if small(p).ends_with(".exe") => Marks { exe: small(p), ..Marks::default() },
        Openable::With { exe, .. } => Marks { exe: small(exe), ..Marks::default() },
        Openable::File(_) | Openable::Address(_) | Openable::Uri(_) => {
            let kind = match o { Openable::File(p) => p.extension().map(|e| format!(".{}", e.to_string_lossy())), Openable::Uri(u) => u.split_once(':').map(|(s, _)| s.to_string()).filter(|s| s != "shell"), _ => Some("https".into()) };
            let (id, exe) = kind.map(|k| shell::opener(&k)).unwrap_or_default();
            // What only starts others has no window of its own.
            Marks { id, exe: if exe.ends_with("\\openwith.exe") || exe.ends_with("\\rundll32.exe") { String::new() } else { exe }, title: if matches!(o, Openable::File(_)) { plain_name(&named(o)) } else { String::new() }, others: menu.items(Duration::MAX, Duration::ZERO) }
        }
        Openable::Folder(p) => Marks { exe: std::env::var("SystemRoot").map(|r| format!("{r}\\explorer.exe").to_lowercase()).unwrap_or_default(), title: plain_name(&shell::shown_name(p).unwrap_or_else(|| named(o))), ..Marks::default() },
        _ => Marks::default(),
    }
}
/// Its window, when it is open. The one used last of several.
fn open_already(o: &Openable, m: &Marks, stop: &Stop) -> Option<HWND> {
    let chiefs = || all().into_iter().filter(|h| is_real(*h) && owner(*h).is_none());
    match o {
        Openable::Program { .. } => chiefs().find(|h| m.is(*h) == Some(true)),
        Openable::File(_) if m.title.is_empty() => chiefs().find(|h| m.is(*h) == Some(true)),
        // Two files can have the same name. It is this one when the program was started with its whole path; else Windows is asked to open it,
        // and most programs then show the window that has it.
        Openable::File(p) => { let path = p.to_string_lossy().to_lowercase(); chiefs().find(|h| has_words(&plain_name(&title(*h)), &m.title) && command_line(program(*h)).is_some_and(|c| c.to_lowercase().contains(&path))) }
        Openable::Folder(p) => { if !chiefs().any(|h| class(h) == "CabinetWClass" && { let t = plain_name(&title(h)); has_words(&t, &m.title) || t.contains(&p.to_string_lossy().to_lowercase()) }) { return None; } let p = p.clone(); ask(move || shell::explorer_at(&p)).wait(Duration::from_millis(700), stop).ok().flatten().map(hwnd).filter(|h| is_there(*h)) }
        Openable::Window(id, _) => Some(hwnd(*id)),
        _ => None,
    }
}

/// It takes messages, has something in it and, when it is in front, has given the keyboard to something.
pub fn is_usable(h: HWND) -> bool {
    if !answers(h, Duration::from_millis(15)) { return false; }
    let framed = class(h) == "ApplicationFrameWindow";
    if framed && program(h) == thread(h).1 { return false; }
    if front() != Some(h) { return true; }
    let of = if framed { children(h).into_iter().find(|c| thread(*c).1 != thread(h).1).map_or(thread(h).0, |c| thread(c).0) } else { thread(h).0 };
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(of, &mut g) }.is_ok() && !g.hwndFocus.is_invalid()
}

fn no_start(e: NoStart, o: &Openable) -> Trouble {
    let name = named(o);
    match e {
        NoStart::NoProgram => trouble(Snag::Refused, match o { Openable::File(p) if p.extension().is_some() => format!("Windows has no program for .{} files. Open the program that is to show it, and open the file from there", p.extension().unwrap_or_default().to_string_lossy()), _ => format!("Windows has no program that opens '{name}'") }),
        NoStart::NotThere => trouble(Snag::NotThere, format!("'{name}' is no longer there")),
        NoStart::Refused => trouble(Snag::Refused, format!("'{name}' was not allowed to start: the person said no, or whoever looks after this computer has forbidden it")),
        NoStart::Failed(w) => trouble(Snag::Failed, format!("'{name}' could not be started: {w}")),
    }
}

/// How long a program may take before its first window.
const MOST: Duration = Duration::from_secs(20);

/// `stirred` tells whether anything has changed in the window that was in front. `is_held`: that one runs as administrator, and Windows lets
/// nothing come in front of it by itself.
pub fn open(o: &Openable, menu: &Menu, guard: &Guard, stirred: &dyn Fn() -> bool, is_held: bool, stop: &Stop) -> Result<(Did, Option<HWND>), Trouble> {
    let name = named(o);
    if let Openable::File(p) | Openable::Folder(p) = o && !p.exists() { return Err(trouble(Snag::NotThere, format!("there is no '{}'", p.display()))); }
    let m = marks(o, menu);
    if let Some(h) = open_already(o, &m, stop) {
        let d = desk::forward(h, guard, stop)?;
        return Ok((Did { seen: d.seen, what: if matches!(o, Openable::Window(..)) { d.what } else { format!("{}; it was open already", d.what) } }, Some(h)));
    }
    let what = match o {
        Openable::Program { id, .. } => {
            // On a desktop of our own only what is started by its file stays there. The rest would come up in front of the person.
            if is_hidden() { if m.exe.is_empty() { return Err(trouble(Snag::OutOfReach, format!("'{name}' would open in front of the person: it can only be used on their own screen"))); } m.exe.clone() } else { format!("shell:AppsFolder\\{id}") }
        }
        Openable::File(p) => p.to_string_lossy().into_owned(),
        // With its end, or a program with the same name beside it is started.
        Openable::Folder(p) => { let s = p.to_string_lossy(); if s.ends_with('\\') { s.into_owned() } else { format!("{s}\\") } }
        Openable::Address(a) | Openable::Uri(a) => a.clone(),
        Openable::With { exe, .. } => exe.to_string_lossy().into_owned(),
        Openable::Window(..) => return Err(trouble(Snag::NotThere, "that window is no longer there")),
    };
    if is_hidden() && !matches!(o, Openable::Program { .. } | Openable::File(_)) { return Err(trouble(Snag::OutOfReach, format!("'{name}' would open in front of the person: it can only be used on their own screen"))); }
    let before = Desk::now();
    desk::let_come(guard);
    let started = shell::start(&what, &match o { Openable::With { what, .. } => format!("\"{what}\""), _ => String::new() });
    let h = come(o, &m, &before, &started, stirred, is_held, stop)?;
    let took = started.took();
    let Some((h, is_sure)) = h else {
        let f = front().map_or_else(String::new, |f| format!("; '{}' is in front", desk::called(f)));
        return Ok((Did { seen: Seen::Unknown, what: match o { Openable::Program { .. } | Openable::File(_) => format!("started '{name}', but no window of it has come in {} s{f}. Do not start it again: wait and look", took.as_secs()), _ => format!("asked Windows to open '{name}', but no window has changed: one may have shown it already{f}. Look before going on") } }, None));
    };
    // Windows lets some come up behind.
    let mut end = String::new();
    if !is_hidden() && stop.until(Duration::from_millis(200), || desk::is_in_front(h).then_some(())).is_none() { if stop.is_set() { return Err(trouble(Snag::Stopped, "stopped")); } end = match desk::forward(h, guard, stop) { Ok(_) => String::new(), Err(t) => format!(", but {}", t.why) }; }
    if !is_sure { return Ok((Did { seen: Seen::Unknown, what: format!("started '{name}', and the window '{}' came up{end}. It is not sure that it is the one: look before going on", title(h)) }, Some(h))); }
    Ok((Did { seen: Seen::Yes, what: format!("opened '{name}': its window '{}' is ready{end}", title(h)) }, Some(h)))
}

/// The window that shows it, when it can be used, and whether it is surely that one. None when none came.
fn come(o: &Openable, m: &Marks, before: &Desk, started: &Asked<Result<Option<u32>, NoStart>>, stirred: &dyn Fn() -> bool, is_held: bool, stop: &Stop) -> Result<Option<(HWND, bool)>, Trouble> {
    let began = Instant::now();
    let (mut pid, mut ran, mut quiet): (Option<u32>, bool, Option<Instant>) = (None, false, None);
    // When each new one was first seen, for those nobody can be sure of.
    let mut seen: HashMap<isize, Instant> = HashMap::new();
    let is_program = matches!(o, Openable::Program { .. } | Openable::File(_));
    // File Explorer itself says which folder a window shows; its title comes late, and two folders may be called the same.
    let shows = |h: HWND, most: u64| match o { Openable::Folder(p) => { let p = p.clone(); stop.until(Duration::from_millis(most), || { let p = p.clone(); (ask(move || shell::explorer_at(&p)).wait(Duration::from_millis(700), stop).ok().flatten() == Some(id_of(h))).then_some(()) }).is_some() } _ => true };
    loop {
        if stop.is_set() { return Err(trouble(Snag::Stopped, "stopped while it was opening. It may still come up")); }
        if !ran { match started.wait(Duration::ZERO, stop) { Ok(r) => { ran = true; pid = r.map_err(|e| no_start(e, o))?; } Err(Late::Stopped) => continue, Err(Late::TooLong) => if began.elapsed() > Duration::from_millis(700) && is_shut_out() { return Err(trouble(Snag::ShutOut, format!("Windows asks the person whether '{}' may start. Only they can answer: wait, then look whether it has opened, and do not open it again", named(o)))); } } }
        let now: Vec<HWND> = all().into_iter().filter(|h| is_real(*h)).collect();
        let f = front();
        let mut best: Option<(u8, HWND)> = None;
        for h in now {
            let new = before.is_new(h);
            // It was in front and shows something else now: another page of the same settings, for one, under the same title.
            let turned = !new && f == Some(h) && before.front == f && ran && matches!(o, Openable::Uri(_)) && stirred();
            // A program that was open shows it in the window it had, and that stays behind.
            let is_behind = is_held && !new && !is_program && ran && f == before.front && f != Some(h) && began.elapsed() > Duration::from_millis(500);
            if !new && !turned && !is_behind && !before.is_renamed(h) && !(f == Some(h) && before.front != f) { continue; }
            let own = m.is(h);
            let has_name = !m.title.is_empty() && has_words(&plain_name(&title(h)), &m.title);
            let age = seen.entry(id_of(h)).or_insert_with(Instant::now).elapsed();
            // 0 is sure. What comes after is taken when nothing better has come for a while.
            let how = match (new, own, has_name) {
                // A folder is shown by a window of its own kind. File Explorer has others that may come forward just then: a question about a file, for one.
                _ if matches!(o, Openable::Folder(_)) && !matches!(class(h).as_str(), "CabinetWClass" | "ExploreWClass") => continue,
                (_, Some(true), true) if !matches!(o, Openable::Folder(_)) => 0,
                (true, Some(true), _) if !matches!(o, Openable::Folder(_)) && (m.title.is_empty() || !is_program) => 0,
                (true, _, _) if pid.is_some_and(|p| p == program(h)) => 0,
                (_, _, true) if is_program => 0,
                (_, Some(true), false) if matches!(o, Openable::Folder(_)) => 1,
                // Whether it shows that now is for a look to say.
                (_, Some(true), false) if is_behind && !before.is_renamed(h) => 2,
                (_, _, false) if is_behind && !before.is_renamed(h) => continue,
                // The browser that was open has got one more page, or came forward.
                (false, Some(true), _) if matches!(o, Openable::Address(_) | Openable::Folder(_) | Openable::Uri(_) | Openable::With { .. }) => 0,
                (true, Some(true), _) => 1,
                (_, None, _) if new || f == Some(h) => if age > Duration::from_millis(80) { 1 } else { continue },
                // A program that starts another, whose window is not known by any mark: the one in front, of a program that was not running before.
                // One that was running may show a window just now for any reason of its own.
                (true, Some(false), _) if is_program && f == Some(h) && age > Duration::from_millis(600) && crate::win::began(program(h)).is_some_and(|t| t >= before.at) => 2,
                _ => continue,
            };
            if best.is_none_or(|(b, _)| how < b) { best = Some((how, h)); }
        }
        // A window of Windows' own that lies over all others and is not among them: which program shall open it, for one.
        if let Some(q) = f.filter(|q| before.front != f && title(*q).is_empty() && !all().contains(q)) && seen.entry(id_of(q)).or_insert_with(Instant::now).elapsed() > Duration::from_millis(500) {
            return Err(trouble(Snag::ShutOut, format!("Windows asks something before it opens '{}' ('{}'): look at the screen and answer it, or let the person choose", named(o), class(q))));
        }
        if let Some((how, h)) = best {
            let age = seen.get(&id_of(h)).map_or(Duration::ZERO, Instant::elapsed);
            // It can be used, or it has stood there so long that it will not say more.
            if (is_usable(h) || age > Duration::from_millis(3000) && answers(h, Duration::from_millis(15))) && (how == 0 || age > Duration::from_millis(250)) && is_there(h) && size(h) != Size::Minimised { return Ok(Some((h, how < 2 && (how == 0 || m.is(h).is_some()) && shows(h, 2500)))); }
            quiet = None;
        } else if ran {
            // Windows has done its part. A page in an open window is there at once, a program may take its time.
            let since = *quiet.get_or_insert_with(Instant::now);
            // The program that shows such pages is in front, and nothing in it changes: most likely it showed that one all along.
            let shows_it = matches!(o, Openable::Uri(_)) && since.elapsed() > Duration::from_millis(1500) && f.is_some_and(|f| before.front == Some(f) && m.is(f) == Some(true));
            if shows_it || !is_program && since.elapsed() > Duration::from_secs(if matches!(o, Openable::Folder(_)) { 9 } else { 4 }) || since.elapsed() > MOST || pid.is_some_and(|p| exe(p).is_none()) && since.elapsed() > Duration::from_secs(6) { return Ok(None); }
        }
        if began.elapsed() > MOST + Duration::from_secs(10) { return Ok(None); }
        stop.rest(Duration::from_millis(if began.elapsed() < Duration::from_secs(3) { 10 } else { 20 }));
    }
}
