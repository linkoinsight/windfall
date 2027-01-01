//! The one page that is seen when the downloaded file is opened: which languages, one button. And the question when it is taken away again.
use crate::app::spoken;
use crate::faces::button;
use crate::panes::{language_picks, percent};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use wf_base::json::Json;
use wf_base::settings::Settings;
use wf_base::{files, log};
use wf_ui::{Button, Did, Labels, Looks, Pick, Setup, Ui};
use wf_setup::Start;
use wf_voice::{Ahead, Comes};
use wf_words::Words;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow};

enum Step { Did(Did), /** How far the languages have come. */ Fetched(Comes), At(f32), Over(Result<PathBuf, String>), /** The file was opened once more. */ Shown }

fn looks(w: &Words) -> Looks {
    let s = |k: &str| w.say(k, &[]);
    Looks { language: w.language().into(), labels: Labels { stop: s("button.stop"), close: s("button.close"), copy: s("button.copy"), copied: s("button.copied"), write_instead: s("button.type"), send: s("button.send"), find: s("setup.find"), nothing: s("leaf.nothing"), press_keys: s("settings.keys.choose") }, ..Looks::default() }
}
fn own_words() -> Words { Words::of(&Settings::of_person().text("language").filter(|l| l != "auto").or_else(|| wf_words::of_windows().first().cloned()).unwrap_or_else(|| "en".into())) }
/// Beside the button: "Fetching languages, 34 %" while they come, else "Downloads 136 MB" and why not yet, and nothing when nothing is missing.
fn foot(w: &Words, came: Comes, missing: u64) -> String {
    match came { _ if missing == 0 => String::new(), Comes::Part(p) => w.say("setup.speech", &[("percent", &percent(p))]), c => w.say(if c == Comes::Waits { "setup.waits" } else { "setup.total" }, &[("size", &crate::fetch::size(missing))]) }
}
/// What they have ticked is kept. Nothing at all: they only want to type, so nothing is heard and nothing is fetched for it, until they switch it on in the settings.
fn keep(s: &Settings, on: &[String]) -> std::io::Result<()> {
    if s.is("enableVoiceSession", true) == on.is_empty() { s.set("enableVoiceSession", !on.is_empty())?; }
    if on.is_empty() { Ok(()) } else { s.set("speechLanguages", Json::List(on.iter().cloned().map(Json::Str).collect())) }
}
/// The page that stands there already comes up, also out of the taskbar.
fn to_the_front(ui: &Ui) {
    for h in ui.own_windows().into_iter().map(|h| HWND(h as _)) {
        // SAFETY: a window that is gone gives an error and nothing worse.
        unsafe { if IsWindowVisible(h).as_bool() { if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); } let _ = SetForegroundWindow(h); } }
    }
}

pub fn page() -> i32 {
    // Two of them would fetch into the same files, and closing the one would take away what the other had just installed.
    let Start::First(only) = wf_setup::only_page() else { return 0 };
    let windows = wf_words::of_windows();
    let settings = Settings::of_person();
    let w = Words::of(&settings.text("language").filter(|l| l != "auto").or_else(|| windows.first().cloned()).unwrap_or_else(|| "en".into()));
    let was_here = files::home().join("config.json").exists();
    let (to, from) = channel();
    let its = to.clone();
    let ui = Ui::start(looks(&w), Box::new(move |d| { let _ = its.send(Step::Did(d)); }));
    let its = to.clone();
    only.when_shown(Box::new(move || { let _ = its.send(Step::Shown); }));
    // Whoever has switched the voice off before gets nothing ticked, or this would switch it on again.
    let mut picks: Vec<Pick> = language_picks(&if settings.is("enableVoiceSession", true) { spoken(&crate::app::chosen_languages(&settings), &windows) } else { Vec::new() });
    let models = files::home().join("models");
    let page_of = |picks: &[Pick], came: Comes, progress: Option<f32>, trouble: Option<String>| {
        let mut text = format!("{} {}", w.say("setup.text", &[]), w.say("setup.private", &[]));
        if was_here { text.push_str(&format!(" {}", w.say("setup.kept", &[]))); }
        let missing = crate::fetch::needed(&chosen(picks), &models);
        let total = if progress.is_some() { w.say("setup.installing", &[]) } else { foot(&w, came, missing) };
        let trouble = trouble.or_else(|| match came { Comes::Full(n) if progress.is_none() && missing > 0 => crate::fetch::no_room(&w, Some(n)), _ => None });
        Setup { title: w.say("setup.title", &[]), text, languages: picks.to_vec(), total, button: Button { is_first: true, ..button("install", w.say("setup.install", &[])) }, progress, trouble, find: w.say("setup.find", &[]) }
    };
    let show = |picks: &[Pick], came: Comes, progress: Option<f32>, trouble: Option<String>| ui.setup(page_of(picks, came, progress, trouble));
    show(&picks, Comes::Nothing, None, None);
    // What a Windfall that is in its place listens with, as its settings are now.
    let heard = || heard_by(wf_setup::installed().as_deref(), &spoken(&crate::app::chosen_languages(&Settings::of_person()), &windows));
    // What the ticked languages need comes while the page is read: once Windfall has started it hears at once, or soon.
    let its = to.clone();
    let mut ahead = Some(Ahead::start(&models, &chosen(&picks), move |p| { let _ = its.send(Step::Fetched(p)); }));
    let (mut goes_on, mut is_closed, mut at, mut came, mut trouble) = (false, false, 0.0, Comes::Nothing, None);
    for s in from {
        match s {
            Step::Did(Did::Languages(on)) if !goes_on => {
                for p in &mut picks { p.on = on.contains(&p.id); }
                if let Some(a) = &ahead { a.want(&chosen(&picks)); }
                trouble = None;
                // What was said of the others holds no more. A closed page never comes back for this.
                if came != Comes::Waits { came = Comes::Nothing; }
                ui.setup_news(page_of(&picks, came, None, None));
            }
            Step::Fetched(p) => { came = p; if !goes_on { ui.setup_news(page_of(&picks, came, None, trouble.clone())); } }
            Step::Did(Did::Button(b)) if b == "install" && !goes_on => {
                (goes_on, at, trouble) = (true, 0.0, None);
                show(&picks, came, Some(0.0), None);
                let to = to.clone();
                std::thread::spawn(move || { let each = to.clone(); let r = wf_setup::install(&mut |p| { let _ = each.send(Step::At(p)); }); let _ = to.send(Step::Over(r)); });
            }
            Step::At(p) => { at = p; ui.setup_news(page_of(&picks, came, Some(p), None)); }
            // Closed while it installs, and the file is opened once more: no second page comes, so this one comes back.
            Step::Shown if is_closed => { is_closed = false; show(&picks, came, Some(at), None); }
            Step::Shown => to_the_front(&ui),
            // It is ended before Windfall starts, which goes on with what is half here: never two at the same file.
            Step::Over(r) => match r.and_then(|p| {
                if let Some(a) = ahead.take() { came = Comes::Nothing; if chosen(&picks).is_empty() { a.forget(&[]); } else { a.end(); } }
                // Not before it is in its place: when that fails the one before is started again, and would be deaf or hear other languages.
                if let Err(e) = keep(&settings, &chosen(&picks)) { log::note("setup", format!("languages not kept: {e}")); }
                // What stands in the settings now was written here: there was no Windfall before that this one comes after.
                if !was_here { let _ = settings.set("lastVersion", wf_setup::version()); }
                wf_setup::start_after_me(&p, &[])
            }) {
                Ok(()) => { ui.end(); return 0; }
                Err(e) => {
                    log::note("setup", e);
                    // Nobody sees this page any more, and it would only be in the way of the next one.
                    if is_closed { ui.end(); drop(only); if let Some(a) = ahead.take() { a.forget(&heard()); } return 1; }
                    goes_on = false;
                    // The program itself, and once more for other apps.
                    let its = std::env::current_exe().and_then(std::fs::metadata).map_or(0, |m| m.len() * 2);
                    trouble = crate::fetch::no_room(&w, wf_voice::lacks(&files::local(), its)).or_else(|| Some(w.say("setup.failed", &[])));
                    show(&picks, came, None, trouble.clone());
                }
            },
            // It goes on out of sight, and the page does not come back for it.
            Step::Did(Did::WindowClosed) if goes_on => is_closed = true,
            // Closed without the button: what has come goes again. Not what was here before, and not what a Windfall hears with that is in its place, perhaps
            // through another page like this one.
            Step::Did(Did::WindowClosed) => { ui.end(); drop(only); if let Some(a) = ahead.take() { a.forget(&heard()); } return 0; }
            _ => {}
        }
    }
    0
}
fn chosen(p: &[Pick]) -> Vec<String> { p.iter().filter(|p| p.on).map(|p| p.id.clone()).collect() }
/// Of these languages the ones that the installed Windfall hears with the files that are fetched here: all of them, or none. 0.17 had others.
fn heard_by(installed: Option<&str>, languages: &[String]) -> Vec<String> { if installed.is_some_and(|v| wf_setup::is_newer(v, "0.17.99")) { languages.to_vec() } else { Vec::new() } }

/// A Windfall before 0.18 holds the place and cannot be closed, as when somebody runs it as administrator. Said, and never just gone without a word.
pub fn stuck() -> i32 {
    log::note("setup", "0.17 runs and cannot be closed, perhaps because it runs as administrator");
    let w = own_words();
    let ui = Ui::start(looks(&w), Box::new(|_| {}));
    ui.show(crate::faces::line(wf_ui::Sign::Trouble, w.say("update.failed", &[])));
    std::thread::sleep(std::time::Duration::from_secs(12));
    ui.end();
    1
}
/// "Uninstall" in Windows' settings. `quietly` asks nothing and keeps what is the person's.
pub fn away(quietly: bool) -> i32 {
    let gone = |all: bool| {
        // Other apps would go on looking for us.
        for a in wf_door::apps().iter().filter(|a| a.is_linked) { let _ = wf_door::link(&a.id, false); }
        wf_setup::remove(all)
    };
    if quietly { return i32::from(gone(false).is_err()); }
    let w = own_words();
    let (to, from) = channel();
    let ui = Ui::start(looks(&w), Box::new(move |d| { let _ = to.send(d); }));
    ui.show(wf_ui::Face::Question(wf_ui::Question {
        title: w.say("setup.remove", &[]), note: w.say("setup.remove.text", &[]), yes: button("some", w.say("button.remove", &[])), no: button("none", w.say("button.cancel", &[])),
        more: vec![button("all", w.say("setup.remove.all", &[]))], seconds: f32::INFINITY, ..wf_ui::Question::default()
    }));
    for d in from {
        let all = match d { Did::Yes(_) => false, Did::More(_) => true, Did::No(_) | Did::Unanswered(_) | Did::Close => break, _ => continue };
        let r = gone(all);
        ui.show(crate::faces::line(if r.is_ok() { wf_ui::Sign::Done } else { wf_ui::Sign::Trouble }, w.say(if r.is_ok() { "setup.removed" } else { "settings.refused" }, &[])));
        std::thread::sleep(std::time::Duration::from_secs(3));
        ui.end();
        return i32::from(r.is_err());
    }
    ui.end();
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_windfall_that_hears_with_these_files_keeps_them() {
        let l = ["de".to_string()];
        for v in [None, Some("0.17.12"), Some("what")] { assert!(heard_by(v, &l).is_empty(), "{v:?}"); }
        for v in ["0.18.0", "0.18.3", "1.0.0"] { assert_eq!(heard_by(Some(v), &l), l, "{v}"); }
    }
    #[test]
    fn beside_the_button_stands_what_comes_or_how_much_is_missing() {
        let w = Words::of("en");
        assert_eq!(foot(&w, Comes::Part(0.34), 90_000_000), "Fetching languages, 34 %");
        assert_eq!(foot(&w, Comes::Nothing, 90_000_001), "Downloads 91 MB");
        // Why nothing comes yet, where the connection costs. A disk that is full is told above it.
        assert_eq!(foot(&w, Comes::Waits, 90_000_001), "Downloads 91 MB when you install, as this connection can cost extra");
        assert_eq!((foot(&w, Comes::Full(1), 90_000_001), crate::fetch::no_room(&w, Some(12_000_001)).as_deref(), crate::fetch::no_room(&w, None)), ("Downloads 91 MB".into(), Some("There is too little space on the disk. 13 MB more is needed."), None));
        // All of it is here, or nothing is ticked: there is nothing to say, and no "Downloads 0 MB".
        assert_eq!([Comes::Nothing, Comes::Waits, Comes::Full(1)].map(|c| foot(&w, c, 0)), ["", "", ""]);
    }
    #[test]
    fn who_ticks_no_language_only_types() {
        let d = std::env::temp_dir().join(format!("wf-ticked-{}", std::process::id()));
        let s = Settings::open(d.join("config.json"));
        let now = || (s.is("enableVoiceSession", true), s.list("speechLanguages"));
        keep(&s, &["sv".into(), "en".into()]).unwrap();
        // What was so already is not written down.
        assert!(now() == (true, vec!["sv".into(), "en".into()]) && s.get("enableVoiceSession").is_null());
        keep(&s, &[]).unwrap();
        assert!(!now().0);
        // They have thought better of it, or install it once more.
        keep(&s, &["de".into()]).unwrap();
        assert_eq!(now(), (true, vec!["de".into()]));
        std::fs::remove_dir_all(d).unwrap();
    }
}
