//! Hears sound files as if they came from the microphone, in real time and through the real process, and prints when each thing was told, counted
//! from the beginning of the file.
//!   hear <folder of packs> <languages: sv,en> <talk|held|wake|phrase> [wake=<phrase>] [always=<phrases,…>] [lead=<ms of quiet before>] <file.wav>…
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use wf_voice::sound::{RATE, loud, read_wav};
use wf_voice::{Heard, Listen, Voice, Ways};

/// Where the voice begins and ends, by loudness: seconds.
fn voice(x: &[f32]) -> (f32, f32) {
    let l: Vec<f32> = x.chunks(RATE / 50).map(loud).collect();
    let mut s = l.clone();
    s.sort_by(f32::total_cmp);
    let most = s.get(s.len() * 9 / 10).copied().unwrap_or(0.0) * 0.12;
    (l.iter().position(|v| *v > most).unwrap_or(0) as f32 * 0.02, l.iter().rposition(|v| *v > most).unwrap_or(0) as f32 * 0.02 + 0.02)
}
fn until(from: &Receiver<(Instant, Heard)>, end: Instant, each: &mut dyn FnMut(Instant, Heard) -> bool) { while let Ok((t, h)) = from.recv_timeout(end.saturating_duration_since(Instant::now())) { if !each(t, h) { return; } } }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [packs, languages, how, files @ ..] = &args[..] else { return println!("hear <packs> <languages> <talk|held|wake|phrase> [wake=<phrase>] <files>") };
    let wake = files.iter().find_map(|f| f.strip_prefix("wake=")).map(String::from);
    let always: Vec<String> = files.iter().find_map(|f| f.strip_prefix("always=")).map(|a| a.split(',').map(String::from).collect()).unwrap_or_default();
    let lead = files.iter().find_map(|f| f.strip_prefix("lead=")).and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let l = match how.as_str() { "held" => Listen::Held, "wake" => Listen::Wake, "phrase" => Listen::Phrase, _ => Listen::Talk };
    // The same file each time, with another content: the microphone reads it when it is opened.
    let sound: PathBuf = std::env::temp_dir().join(format!("wf-hear-{}.wav", std::process::id()));
    if std::env::var_os("WINDFALL_EAR").is_none() { unsafe { std::env::set_var("WINDFALL_EAR", std::env::current_exe().unwrap().with_file_name("ear.exe")) }; }
    unsafe { std::env::set_var("WINDFALL_EAR_IN", &sound) };
    wf_voice::sound::write_wav(&sound, &[0.0; RATE], RATE).unwrap();
    let (to, from) = channel();
    let v = Voice::start(Ways { folder: packs.into(), languages: languages.split(',').map(String::from).collect(), wake, always, ..Ways::default() }, Box::new(move |h| { let _ = to.send((Instant::now(), h)); }));
    // Until the process is there: what is measured is not its start.
    v.listen(Listen::Talk);
    until(&from, Instant::now() + Duration::from_secs(15), &mut |_, h| !matches!(h, Heard::Level(_)));
    v.listen(Listen::Off);
    std::thread::sleep(Duration::from_millis(100));
    for f in files.iter().filter(|f| !["wake=", "lead=", "always="].iter().any(|p| f.starts_with(p))) {
        let x = match read_wav(Path::new(f)) { Ok(x) => x, Err(why) => { println!("{f}: {why}"); continue; } };
        let x: Vec<f32> = (0..lead * RATE / 1000).map(|i| if i % 2 == 0 { 1e-4 } else { -1e-4 }).chain(x).collect();
        let (begins, ends) = voice(&x);
        println!("# {f}\n  the voice goes from {begins:.2} to {ends:.2} s");
        wf_voice::sound::write_wav(&sound, &x, RATE).unwrap();
        while from.try_recv().is_ok() {}
        let called = Instant::now();
        v.listen(l);
        let mut start = None;
        let mut let_go = false;
        let long = Duration::from_secs_f32(ends + 3.0);
        // Awake its beginning is known by the first level, else nearly.
        while called.elapsed() < long {
            let end = called + if l == Listen::Held && !let_go { Duration::from_secs_f32(ends + 0.05) } else { long };
            let mut whole = false;
            until(&from, end, &mut |t, h| {
                if matches!(h, Heard::Level(_)) { if start.is_none() { start = Some(t - Duration::from_millis(32)); println!("  open after {} ms", (t - called).as_millis().saturating_sub(32)); } return true; }
                println!("  {:7.3}  {h:?}", t.duration_since(start.unwrap_or(called)).as_secs_f32());
                whole = matches!(h, Heard::Whole { .. });
                !(whole && t.duration_since(start.unwrap_or(called)).as_secs_f32() > ends)
            });
            if l == Listen::Held && !let_go { let_go = true; println!("  {:7.3}  let go", start.unwrap_or(called).elapsed().as_secs_f32()); v.listen(Listen::Off); } else if whole { break; }
        }
        v.listen(Listen::Off);
        std::thread::sleep(Duration::from_millis(60));
    }
    v.end();
    std::thread::sleep(Duration::from_millis(400));
    let _ = std::fs::remove_file(sound);
}
