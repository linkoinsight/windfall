//! With the real microphone and speakers of a computer that may be used for it: only with WINDFALL_SCREEN_TESTS=1, and with a folder of packs in WINDFALL_PACKS.
//! Each prints what it met, since what is right depends on what the computer has.
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use wf_voice::{Heard, Ill, Listen, Voice, Ways, microphones};

fn may() -> Option<PathBuf> {
    if std::env::var("WINDFALL_SCREEN_TESTS").as_deref() != Ok("1") { println!("not tried: WINDFALL_SCREEN_TESTS is not 1"); return None; }
    // The process stands beside the test, or where it is built.
    let exe = std::env::current_exe().ok()?;
    if let Some(ear) = exe.ancestors().flat_map(|a| [a.join("ear.exe"), a.join("examples/ear.exe")]).find(|e| e.is_file()) { unsafe { std::env::set_var("WINDFALL_EAR", ear) }; }
    Some(std::env::var_os("WINDFALL_PACKS").map_or(std::env::temp_dir().join("wf-no-packs"), PathBuf::from))
}
fn start(folder: PathBuf) -> (Voice, Receiver<(Instant, Heard)>) {
    let (to, from) = channel();
    (Voice::start(Ways { folder, languages: vec!["en".into()], ..Ways::default() }, Box::new(move |h| { let _ = to.send((Instant::now(), h)); })), from)
}
fn told(from: &Receiver<(Instant, Heard)>, s: f32) -> Vec<(Instant, Heard)> { let end = Instant::now() + Duration::from_secs_f32(s); std::iter::from_fn(|| from.recv_timeout(end.saturating_duration_since(Instant::now())).ok()).collect() }

#[test]
fn the_microphone_gives_sound_or_it_is_told_why_not() {
    let Some(folder) = may() else { return };
    let all = microphones();
    println!("{} microphones", all.len());
    assert!(all.iter().all(|(id, name)| !id.is_empty() && !name.is_empty()));
    let (v, from) = start(folder);
    let now = Instant::now();
    v.listen(Listen::Talk);
    let t = told(&from, 5.0);
    let levels = t.iter().filter(|(_, h)| matches!(h, Heard::Level(_))).count();
    let troubles: Vec<&Heard> = t.iter().map(|t| &t.1).filter(|h| matches!(h, Heard::Trouble(i) if *i != Ill::NoPack)).collect();
    if let Some((at, _)) = t.iter().find(|(_, h)| matches!(h, Heard::Level(_))) { println!("sound {} ms after the asking, {levels} steps in 5 s", at.duration_since(now).as_millis()); }
    println!("{troubles:?}");
    if all.is_empty() { assert_eq!((levels, troubles), (0, vec![&Heard::Trouble(Ill::NoMicrophone)])); } else { assert!(levels > 100 || !troubles.is_empty()); }
    v.end();
}
#[test]
fn it_speaks_through_the_speakers_or_ends_without() {
    let Some(folder) = may() else { return };
    let (v, from) = start(folder);
    for hush in [false, true] {
        let now = Instant::now();
        v.say("One, two, three, and four.", Some("en"), true);
        let mut t = told(&from, if hush { 1.5 } else { 8.0 });
        if hush { v.hush(); t.extend(told(&from, 1.0)); }
        println!("{:?}", t.iter().map(|(at, h)| (at.duration_since(now).as_millis(), h)).collect::<Vec<_>>());
        assert!(matches!(t.last(), Some((_, Heard::WeSpeak(false)))));
    }
    v.end();
}
