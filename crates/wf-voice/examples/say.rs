//! Says texts into sound files through the real process, and prints how long it took until the first sound went out.
//!   say <folder of packs> <out folder> <language or -> <text>…
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use wf_voice::{Heard, Voice, Ways};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [packs, folder, language, texts @ ..] = &args[..] else { return println!("say <packs> <out folder> <language or -> <texts>") };
    let out = Path::new(folder).join("now.wav");
    if std::env::var_os("WINDFALL_EAR").is_none() { unsafe { std::env::set_var("WINDFALL_EAR", std::env::current_exe().unwrap().with_file_name("ear.exe")) }; }
    unsafe { std::env::set_var("WINDFALL_EAR_OUT", &out) };
    let (to, from) = channel();
    let v = Voice::start(Ways { folder: packs.into(), languages: ["en", "sv"].map(String::from).into(), ..Ways::default() }, Box::new(move |h| { let _ = to.send((Instant::now(), h)); }));
    for (i, t) in texts.iter().enumerate() {
        let start = Instant::now();
        v.say(t, (language != "-").then_some(language), true);
        while let Ok((at, h)) = from.recv_timeout(Duration::from_secs(30)) {
            println!("{i:3} {:7.3}  {h:?}", at.duration_since(start).as_secs_f32());
            if matches!(h, Heard::WeSpeak(false) | Heard::Trouble(_)) { break; }
        }
        // The file is written when the speakers are let go of.
        std::thread::sleep(Duration::from_millis(3400));
        let _ = std::fs::copy(&out, Path::new(folder).join(format!("{i:02}.wav")));
    }
    v.end();
    std::thread::sleep(Duration::from_millis(400));
}
