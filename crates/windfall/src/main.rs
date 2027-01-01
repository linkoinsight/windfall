//! Windfall: say it, and it is done. One program with several lives: the app, the worker that acts, the ear, the reader of files, the door for others,
//! the page for installing. Which one it is stands in its first argument; what the app itself does begins in [`the_app`].
#![cfg_attr(not(test), windows_subsystem = "windows")]
mod app;
mod body;
mod brief;
mod desk;
mod dictated;
mod faces;
mod fetch;
mod flow;
mod hands;
mod install;
mod kept;
mod panes;
mod shell;
mod skills;
mod talk;
mod trial;

use app::{App, Happens, Kept, ME, Parts};
use hands::Hands;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::channel;
use talk::{Id, Starter, Talk};
use wf_base::child::Hidden;
use wf_base::settings::Settings;
use wf_base::{files, log};
use wf_setup::{Here, Start};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    std::process::ExitCode::from(live(&args) as u8)
}

fn live(args: &[String]) -> i32 {
    if let Some(code) = wf_setup::called(args) { return code; }
    let second = args.get(1).map_or("", String::as_str);
    // Other apps start us by a name of its own, without any argument.
    let is_tool = std::env::current_exe().ok().and_then(|p| p.file_stem().map(|n| n.to_string_lossy().to_lowercase())).is_some_and(|n| n == "windfall.mcp");
    match args.first().map_or("", String::as_str) {
        "--work" => { let home = files::home(); wf_work::work(wf_work::Links { undo_folder: home.join("undo"), web_folder: home.join("browser"), guard: second.into() }) }
        "--ear" => wf_voice::run(),
        "--reader" => wf_office::reader_main(),
        "--hands" => wf_brain::through_the_door(),
        "--uninstall" => install::away(args.iter().any(|a| a == "--quiet")),
        "--mcp" => as_a_tool(second),
        _ if is_tool => as_a_tool(""),
        _ => match wf_setup::here() {
            // Opened once more from the folder it was downloaded to, long after it was installed: they want Windfall, and not to install it.
            Here::Loose if wf_setup::installed().is_some_and(|v| !wf_setup::is_newer(wf_setup::version(), &v)) && wf_setup::start_after_me(&wf_setup::program(), &[]).is_ok() => 0,
            Here::Loose => install::page(),
            // 0.17 has fetched this one as one of its own: it moves to its own place, and nobody has to do anything.
            Here::OldPlace => {
                // Two of them would each move the other's files.
                let only = match wf_setup::only_one(args.iter().any(|a| a == "--quietly")) { Start::First(o) => o, Start::Other => return 0, Start::Stuck => return install::stuck() };
                // The other one may have done it while this one came up.
                let moved = if wf_setup::installed().is_some_and(|v| !wf_setup::is_newer(wf_setup::version(), &v)) { Ok(wf_setup::program()) } else { wf_setup::install(&mut |_| {}) };
                // It is started before the place is let go of, and waits for us: nobody comes between who would do it all once more.
                let started = moved.and_then(|p| wf_setup::start_after_me(&p, &args.iter().map(String::as_str).collect::<Vec<_>>()));
                drop(only);
                match started { Ok(()) => 0, Err(e) => { log::note("setup", e); the_app(args) } }
            }
            Here::Installed | Here::Store | Here::Trial => the_app(args),
        },
    }
}

/// Between another AI app and Windfall. An assistant of ours that has us among its own tools as well gets none here: it has its hands already.
fn as_a_tool(name: &str) -> i32 {
    if wf_brain::mcp::is_in_hand() {
        let none = wf_brain::mcp::Server { name: "windfall".into(), title: "Windfall".into(), version: wf_setup::version().into(), ..Default::default() };
        wf_brain::mcp::serve(std::io::stdin().lock(), std::io::stdout(), &none, Arc::new(|_, _| wf_brain::mcp::Result::error("this is Windfall already")));
        return 0;
    }
    wf_door::mcp_main(&wf_setup::program(), if name.is_empty() { brief::TOOL } else { name }, wf_work::ABOUT)
}

fn the_app(args: &[String]) -> i32 {
    let how = app::Begun::of(args);
    let only = match wf_setup::only_one(how.quietly) { Start::First(o) => o, Start::Other => return 0, Start::Stuck => return install::stuck() };
    if wf_setup::went_back(&only) { return 0; }
    log::note("app", format!("Windfall {}", wf_setup::version()));
    let (home, me) = (files::home().to_path_buf(), std::env::current_exe().unwrap_or_default());
    let (to, from) = channel::<Happens>();
    let tell = |f: fn() -> Happens| { let to = to.clone(); Box::new(move || { let _ = to.send(f()); }) as Box<dyn Fn() + Send> };
    only.when_shown(tell(|| Happens::Shown));
    only.when_to_end(tell(|| Happens::Quit));
    // Else the next start would take it for a fall.
    wf_ui::when_windows_ends(Box::new(wf_setup::left));

    // Seen first. Whatever takes longer comes to it.
    let ui = { let to = to.clone(); wf_ui::Ui::start(wf_ui::Looks::default(), Box::new(move |d| { let _ = to.send(Happens::Did(d)); })) };
    let guard_name = format!("Windfall{}Guard-{}", files::trial(), std::process::id());
    let guard = { let to = to.clone(); wf_hands::Guard::start(&guard_name, wf_hands::Shortcuts::default(), Box::new(move |h| { let _ = to.send(Happens::Hand(h)); })) };
    let voice = { let to = to.clone(); wf_voice::Voice::start(wf_voice::Ways { folder: home.join("models"), ..Default::default() }, Box::new(move |h| { let _ = to.send(Happens::Heard(h)); })) };

    let settings = Settings::of_person();
    let languages = app::spoken(&app::chosen_languages(&settings), &wf_words::of_windows());
    let (memory, a) = wf_keep::Memory::open(&home);
    let (reflexes, b) = wf_keep::Reflexes::open(&home, &languages);
    let (later, c) = wf_keep::Later::open(&home);
    let (activity, d) = wf_keep::Activity::open(&home);
    let work = std::env::var_os("WINDFALL_HOME").map(|h| PathBuf::from(h).join("jobs")).or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Windfall"))).unwrap_or_else(|| home.join("jobs"));
    let (jobs, e) = wf_keep::Jobs::open(&home, &work);
    for t in [a, b, c, d, e].into_iter().flatten() { log::note("keep", t); }

    // Names of requests are names of events in Windows, so no two starts of Windfall may share one.
    let prefix = format!("Local\\Windfall{}-{}-", files::trial(), std::process::id());
    let starter: Starter = Arc::new(wf_brain::start);
    let of_brains: talk::Tell = { let to = to.clone(); Arc::new(move |id, round, m| { let _ = to.send(Happens::Brain(id, round, m)); }) };
    let of_workers = { let to = to.clone(); move |id: Id| -> hands::Tell { let to = to.clone(); Arc::new(move |round, m| { let _ = to.send(Happens::Worker(id, round, m)); }) } };
    let folder = home.join("work");
    let _ = std::fs::create_dir_all(&folder);
    let hands = Hands::new(me.clone(), &guard_name, folder, None, of_workers(ME));
    let maker: desk::Maker = {
        let (prefix, starter, tell) = (prefix.clone(), starter.clone(), of_brains.clone());
        Box::new(move |id, folder| {
            let desktop = Hidden::new(&format!("Windfall{}-{}-{id}", files::trial(), std::process::id())).map_err(|e| log::note("job", format!("no desktop: {e}"))).ok()?;
            let ways = flow::Ways { talk: format!("t{id}"), mode: String::new(), folder: folder.display().to_string(), prefix: format!("{prefix}{id}-"), mark: brief::mark() };
            Some(Talk::new(id, ways, Hands::new(me.clone(), &guard_name, folder.into(), Some(desktop), of_workers(id)), starter.clone(), tell.clone()))
        })
    };
    let body = body::Real { ui, voice, guard };
    let is_trial = !files::trial().is_empty();
    let body: Box<dyn body::Body> = if is_trial { trial::listen(to.clone()); Box::new(trial::Watched::new(body)) } else { Box::new(body) };
    let mut app = App::new(Parts { settings, to: to.clone(), body, home, kept: Kept { memory, reflexes, later, activity }, hands, starter, tell: of_brains, desk: desk::Desk::new(jobs, maker), prefix });
    let door = { let to = to.clone(); wf_door::Door::open(Box::new(move |c| { let _ = to.send(Happens::Call(c)); })) };
    if let Err(e) = &door { log::note("door", e); }
    app.begin(&how);
    let new = app.run(&from);
    drop(door);
    wf_setup::left();
    if let Some((n, file)) = new && let Err(e) = wf_setup::put_in_place(only, &n, &file, &["--quietly"]) { log::note("update", e); }
    0
}
