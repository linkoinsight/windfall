//! Through the real process, from the asking to what is told. They need the packs (a folder, WINDFALL_PACKS) and make their own sound with our own voice;
//! without them they say so and hold. No microphone is opened and no speaker sounds: both are files.
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use wf_voice::sound::{RATE, read_wav, write_wav};
use wf_voice::{Heard, Ill, Listen, Voice, Ways};

/// One at a time: the names that point to the sound files belong to all of them.
static ONE: Mutex<()> = Mutex::new(());
fn packs() -> Option<PathBuf> { let p = std::env::var_os("WINDFALL_PACKS").map(PathBuf::from); if p.is_none() { println!("not tried: WINDFALL_PACKS names no folder"); } p }
fn file(name: &str) -> PathBuf { std::env::temp_dir().join(format!("wf-ear-{}-{name}.wav", std::process::id())) }
fn ways(packs: PathBuf) -> Ways { Ways { folder: packs, languages: vec!["en".into(), "sv".into()], always: vec!["stop".into(), "stopp".into()], ..Ways::default() } }

/// The example that is nothing but the process.
fn program() -> PathBuf { std::env::current_exe().unwrap().ancestors().map(|a| a.join("examples/ear.exe")).find(|e| e.is_file()).expect("the example ear is built with the tests") }

struct Ear { v: Voice, from: Receiver<(Instant, Heard)>, _one: MutexGuard<'static, ()> }
impl Ear {
    /// `room`: how our voice comes back into the microphone, see src/room.rs.
    fn new(ways: Ways, hears: &[f32], room: &str) -> Ear { Ear::of(program(), ways, hears, room) }
    fn of(exe: PathBuf, ways: Ways, hears: &[f32], room: &str) -> Ear {
        let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        write_wav(&file("in"), hears, RATE).unwrap();
        // Nothing else reads them at this moment.
        for (k, v) in [("WINDFALL_EAR", exe), ("WINDFALL_EAR_IN", file("in")), ("WINDFALL_EAR_OUT", file("out")), ("WINDFALL_EAR_ROOM", room.into())] { unsafe { if v.as_os_str().is_empty() { std::env::remove_var(k) } else { std::env::set_var(k, v) } }; }
        let (to, from) = channel();
        Ear { v: Voice::start(ways, Box::new(move |h| { let _ = to.send((Instant::now(), h)); })), from, _one: one }
    }
    /// What is told, without the loudness, until `last` is or the time is over.
    fn told(&self, s: f32, last: impl Fn(&Heard) -> bool) -> Vec<(Instant, Heard)> {
        let (end, mut all) = (Instant::now() + Duration::from_secs_f32(s), Vec::new());
        while let Ok((t, h)) = self.from.recv_timeout(end.saturating_duration_since(Instant::now())) {
            if matches!(h, Heard::Level(_)) { continue; }
            let done = last(&h);
            all.push((t, h));
            if done { break; }
        }
        all
    }
}
impl Drop for Ear { fn drop(&mut self) { self.v.end(); std::thread::sleep(Duration::from_millis(100)); let _ = std::fs::remove_file(file("in")); } }
/// Our own voice says it into a file.
fn said(packs: PathBuf, text: &str, language: &str) -> Vec<f32> {
    let ear = Ear::new(ways(packs), &[], "");
    ear.v.say(text, Some(language), true);
    let all = ear.told(20.0, |h| *h == Heard::WeSpeak(false));
    assert!(all.iter().any(|(_, h)| *h == Heard::WeSpeak(true)), "{all:?}");
    drop(ear);
    said_last()
}
fn said_last() -> Vec<f32> {
    let x = read_wav(&file("out")).unwrap();
    // It was open before the first word was made.
    let from = x.iter().position(|v| v.abs() > 0.01).unwrap_or(0).saturating_sub(RATE / 20);
    x[from..].to_vec()
}
fn quiet(s: f32) -> Vec<f32> { (0..(s * RATE as f32) as usize).map(|i| if i % 2 == 0 { 1e-4 } else { -1e-4 }).collect() }

fn all(parts: &[&[f32]]) -> Vec<f32> { parts.concat() }
fn whole(told: &[(Instant, Heard)]) -> Vec<String> { told.iter().filter_map(|(_, h)| if let Heard::Whole { text, .. } = h { Some(text.trim_end_matches('.').to_lowercase()) } else { None }).collect() }
fn is_whole(h: &Heard) -> bool { matches!(h, Heard::Whole { .. }) }
fn kinds(told: &[(Instant, Heard)]) -> Vec<&'static str> {
    let mut v: Vec<&str> = told.iter().map(|(_, h)| match h { Heard::Woken => "woken", Heard::Speaks => "speaks", Heard::SoFar { .. } => "so far", Heard::Maybe { .. } => "maybe", Heard::GoesOn => "goes on", Heard::Whole { .. } => "whole", Heard::WeSpeak(true) => "we speak", Heard::WeSpeak(false) => "we are quiet", Heard::Trouble(_) => "trouble", Heard::Well => "well", Heard::Level(_) => "level" }).collect();
    v.dedup();
    v
}

#[test]
fn what_is_said_is_told_once_and_in_order() {
    let Some(packs) = packs() else { return };
    let open = said(packs.clone(), "Open the calculator.", "en");
    let s = open.len() as f32 / RATE as f32;
    let hears = all(&[&quiet(1.0), &open, &quiet(3.0)]);
    // In a talk its end is found.
    let ear = Ear::new(ways(packs.clone()), &hears, "");
    ear.v.listen(Listen::Talk);
    let told = ear.told(1.0 + s + 4.0, is_whole);
    assert_eq!((whole(&told), kinds(&told)), (vec!["open the calculator".into()], vec!["speaks", "so far", "maybe", "whole"]));
    assert!(ear.told(1.0, |_| false).is_empty());
    drop(ear);
    // With the keys held it is over when they are let go, here before the last word is.
    let ear = Ear::new(ways(packs.clone()), &hears, "");
    ear.v.listen(Listen::Held);
    let mut told = ear.told(8.0, |h| *h == Heard::Speaks);
    std::thread::sleep(Duration::from_secs_f32(s - 0.15));
    ear.v.listen(Listen::Off);
    let end = Instant::now();
    told.extend(ear.told(4.0, is_whole));
    assert_eq!((whole(&told), kinds(&told)), (vec!["open the calculator".into()], vec!["speaks", "so far", "whole"]));
    println!("held: whole {} ms after letting go", told.last().unwrap().0.duration_since(end).as_millis());
    drop(ear);
    // Thrown away nothing more is told of it, and the next one is heard.
    let ear = Ear::new(ways(packs), &all(&[&hears, &open, &quiet(3.0)]), "");
    ear.v.listen(Listen::Talk);
    ear.told(8.0, |h| *h == Heard::Speaks);
    ear.v.discard();
    let told = ear.told(8.0 + 2.0 * s, is_whole);
    assert_eq!((whole(&told).len(), kinds(&told).last()), (1, Some(&"whole")));
    assert!(told.iter().position(|(_, h)| *h == Heard::Speaks).is_some_and(|i| i <= 1), "{told:?}");
}
#[test]
fn the_phrase_wakes_it_and_other_talk_does_not() {
    let Some(packs) = packs() else { return };
    let (talk, call) = (said(packs.clone(), "I will call you when the meeting is over.", "en"), said(packs.clone(), "Hey Windfall, open the calculator.", "en"));
    let ear = Ear::new(Ways { wake: Some("hey windfall".into()), ..ways(packs) }, &all(&[&quiet(0.5), &talk, &quiet(1.5), &call, &quiet(3.0)]), "");
    ear.v.listen(Listen::Wake);
    let told = ear.told((talk.len() + call.len()) as f32 / RATE as f32 + 7.0, is_whole);
    assert_eq!((whole(&told), kinds(&told)), (vec!["open the calculator".into()], vec!["woken", "speaks", "so far", "maybe", "whole"]));
}
#[test]
fn it_is_quiet_at_once() {
    let Some(packs) = packs() else { return };
    let ear = Ear::new(ways(packs), &[], "");
    for _ in 0..3 {
        ear.v.say(LONG, Some("en"), true);
        ear.told(20.0, |h| *h == Heard::WeSpeak(true));
        std::thread::sleep(Duration::from_millis(700));
        let now = Instant::now();
        ear.v.hush();
        let told = ear.told(2.0, |h| *h == Heard::WeSpeak(false));
        let after = told.last().expect("it is told").0.duration_since(now);
        println!("quiet {after:?} after the asking");
        assert!(after < Duration::from_millis(60), "{after:?}");
        assert!(ear.told(0.5, |_| false).is_empty());
    }
}
#[test]
fn without_a_pack_it_says_so_and_goes_on_when_it_has_come() {
    let Some(packs) = packs() else { return };
    let folder = std::env::temp_dir().join(format!("wf-ear-packs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let open = said(packs.clone(), "Open the calculator.", "en");
    let ear = Ear::new(ways(folder.clone()), &all(&[&quiet(6.0), &open, &quiet(2.0)]), "");
    ear.v.listen(Listen::Talk);
    let told = ear.told(5.0, |h| matches!(h, Heard::Trouble(_)));
    assert_eq!(told.last().map(|t| &t.1), Some(&Heard::Trouble(Ill::NoPack)));
    // As when it is fetched: each file is there at once and whole.
    for f in std::fs::read_dir(&packs).unwrap().flatten().filter(|f| f.path().is_file() && !f.file_name().to_string_lossy().contains("onnxruntime")) { std::fs::hard_link(f.path(), folder.join(f.file_name())).unwrap(); }
    let told = ear.told(12.0, is_whole);
    drop(ear);
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!((kinds(&told)[0], whole(&told)), ("well", vec!["open the calculator".into()]));
}
#[test]
fn windows_own_voice_speaks_while_ours_is_not_there() {
    let Some(packs) = packs() else { return };
    let folder = std::env::temp_dir().join(format!("wf-ear-no-voice-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // A computer may have no voice for a language: then that is told, and nothing is waited for.
    let ear = Ear::new(ways(folder.clone()), &[], "");
    let speaks = |text: &str, language: &str| { ear.v.say(text, Some(language), true); ear.told(15.0, |h| *h == Heard::WeSpeak(false)).into_iter().map(|t| t.1).collect::<Vec<_>>() };
    assert_eq!(speaks("nuqneH.", "xx"), [Heard::Trouble(Ill::NoVoice), Heard::WeSpeak(false)]);
    // Nothing in it can be said: it ends all the same.
    assert_eq!(speaks(" … ", "en"), [Heard::WeSpeak(false)]);
    let one = [("en", "Open the calculator."), ("sv", "Fakturan ligger på skrivbordet.")].into_iter().find(|(l, text)| speaks(text, l) == [Heard::WeSpeak(true), Heard::WeSpeak(false)]);
    drop(ear);
    let _ = std::fs::remove_dir_all(&folder);
    let Some((language, text)) = one else { return println!("not tried: Windows has no voice for these here") };
    println!("Windows speaks {language}");
    let x = said_last();
    let ear = Ear::new(Ways { languages: vec![language.into()], ..ways(packs) }, &all(&[&quiet(1.0), &x, &quiet(2.0)]), "");
    ear.v.listen(Listen::Talk);
    assert_eq!(whole(&ear.told(4.0 + x.len() as f32 / RATE as f32, is_whole)), [text.trim_end_matches('.').to_lowercase()]);
}
/// The process that was begun from this copy of the program.
fn number(name: &str) -> Option<String> {
    let out = std::process::Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {name}"), "/FO", "CSV", "/NH"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).split("\",\"").nth(1).filter(|n| n.parse::<u32>().is_ok()).map(String::from)
}
#[test]
fn it_is_begun_again_when_it_falls_and_ends_with_the_app() {
    let Some(packs) = packs() else { return };
    let open = said(packs.clone(), "Open the calculator.", "en");
    let name = format!("wf-ear-{}.exe", std::process::id());
    let copy = std::env::temp_dir().join(&name);
    std::fs::copy(program(), &copy).unwrap();
    let ear = Ear::of(copy.clone(), ways(packs), &all(&[&quiet(1.0), &open, &quiet(30.0)]), "");
    ear.v.listen(Listen::Talk);
    assert_eq!(whole(&ear.told(9.0, is_whole)).len(), 1);
    // Somebody ends it from outside: the next one hears the same file from its beginning, without being asked again.
    let first = number(&name).expect("it runs");
    let _ = std::process::Command::new("taskkill").args(["/F", "/PID", &first]).output();
    let end = Instant::now();
    let told = ear.told(12.0, is_whole);
    assert_eq!(whole(&told), ["open the calculator"]);
    println!("heard again {:.1} s after it fell, of which the file itself is {:.1}", end.elapsed().as_secs_f32(), 1.0 + open.len() as f32 / RATE as f32);
    assert!(number(&name).is_some_and(|n| n != first));
    drop(ear);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(number(&name), None);
    let _ = std::fs::remove_file(copy);
}
#[test]
fn one_that_does_not_stand_is_let_be() {
    let folder = std::env::temp_dir();
    // Ends at once, whatever it is told; and one that is not there at all.
    for exe in [PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/where.exe"), folder.join("wf-is-not-there.exe")] {
        let ear = Ear::of(exe, ways(folder.clone()), &[], "");
        ear.v.listen(Listen::Talk);
        let told = ear.told(6.0, |h| matches!(h, Heard::Trouble(_)));
        assert_eq!(told.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), [Heard::Trouble(Ill::Other)]);
        // Whoever waits for the end of what is said waits not in vain.
        ear.v.say("One.", Some("en"), true);
        assert_eq!(ear.told(5.0, |h| *h == Heard::WeSpeak(false)).last().map(|t| &t.1), Some(&Heard::WeSpeak(false)));
        assert!(ear.told(1.0, |_| false).is_empty());
        // Asked again it tries again.
        ear.v.listen(Listen::Talk);
        assert!(!ear.told(6.0, |h| matches!(h, Heard::Trouble(_))).is_empty());
    }
}
/// Whatever comes on its input it goes on, and it ends when nobody is there any more.
#[test]
fn lines_that_mean_nothing_do_it_no_harm() {
    use std::io::{Read, Write};
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut c = std::process::Command::new(program()).env("WINDFALL_EAR_IN", file("none")).env("WINDFALL_EAR_OUT", file("none-out")).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let mut to = c.stdin.take().unwrap();
    for l in [&b""[..], b"{", b"nonsense", b"{\"say\":7}", b"\xff\xfe\x00\x01", b"[[[[[[[[[[[[[[[[", b"{\"listen\":\"talk\"}", b"{\"ways\":{\"folder\":7}}", &[b'x'; 5_000_000][..]] { to.write_all(l).unwrap(); to.write_all(b"\n").unwrap(); }
    std::thread::sleep(Duration::from_millis(500));
    assert!(c.try_wait().unwrap().is_none());
    drop(to);
    let end = Instant::now();
    while c.try_wait().unwrap().is_none() { assert!(end.elapsed() < Duration::from_secs(3), "it stays"); std::thread::sleep(Duration::from_millis(20)); }
    let mut errors = String::new();
    c.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    assert_eq!(errors, "");
}

const LONG: &str = "The invoice from last week is on your desktop now, together with the two others that came on Monday. I have also written a short letter to the bank, and it is open in front of you. Please read it before I send it, because the sum is a little higher than last time.";
/// What is told while we speak for some fifteen seconds and somebody says two things over it, the first at 6 s and the second at 10 s.
fn over_us(packs: PathBuf, first: &[f32], second: &[f32], room: &str) -> Vec<(f32, Heard)> {
    let mut hears = quiet(6.0);
    hears.extend(first);
    hears.extend(quiet(10.0 - hears.len() as f32 / RATE as f32));
    hears.extend(second);
    hears.extend(quiet(3.0));
    let ear = Ear::new(ways(packs), &hears, room);
    ear.v.say("Yes.", Some("en"), true);
    ear.told(20.0, |h| *h == Heard::WeSpeak(false));
    let start = Instant::now();
    ear.v.listen(Listen::Talk);
    ear.v.say(LONG, Some("en"), true);
    let all = ear.told(hears.len() as f32 / RATE as f32 + 4.0, |h| *h == Heard::WeSpeak(false));
    all.into_iter().map(|(t, h)| (t.duration_since(start).as_secs_f32(), h)).collect()
}
#[test]
fn what_we_say_ourselves_is_not_heard_and_somebody_over_it_is() {
    let Some(packs) = packs() else { return };
    let (first, second) = match std::env::var("WINDFALL_TRY_OVER") { Ok(f) => { let mut f = f.split('|').map(|f| read_wav(f.as_ref()).unwrap()); (f.next().unwrap(), f.next().unwrap()) } _ => (said(packs.clone(), "Stop!", "en"), said(packs.clone(), "Open the calculator.", "en")) };
    let rooms = std::env::var("WINDFALL_TRY_ROOMS").unwrap_or("0.5 60 1|1 150 2|0.5 60 1 raw".into());
    let mut good = Vec::new();
    for room in rooms.split('|') {
        let all = over_us(packs.clone(), &first, &second, room);
        println!("{room}");
        for (t, h) in &all { println!("  {t:6.2}  {h:?}"); }
        let text = |from: f32, to: f32| all.iter().filter(|(t, _)| *t > from && *t < to).filter_map(|(_, h)| if let Heard::Whole { text, .. } = h { Some(text.to_lowercase()) } else { None }).collect::<Vec<_>>().join(" ");
        let early = all.iter().filter(|(t, h)| *t < 6.0 && !matches!(h, Heard::WeSpeak(_))).count();
        let ok = early == 0 && text(6.0, 9.9).trim_end_matches(['.', '!']) == "stop" && text(9.9, 99.0).trim_end_matches('.') == "open the calculator";
        println!("  -> {}", if ok { "right" } else { "wrong" });
        good.push(ok);
    }
    if std::env::var_os("WINDFALL_TRY_ROOMS").is_none() { assert_eq!(good, [true, true, false], "with the filter it has to be right, and without it wrong, or nothing is tried here"); }
}
