//! Measured over many sound files at once and not in real time, with the packs that WINDFALL_PACKS names: `cargo test -p wf-voice -- --ignored --nocapture <name>`.
use crate::core::Core;
use crate::reader::{Ask, Job, Reader};
use crate::say::{Speaker, Supertonic};
use crate::sound::{RATE, loud, read_wav, to_rate};
use crate::{Heard, Listen, packs};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// All of the ear but the microphone and the threads.
struct Whole { core: Core, reader: Reader, told: Rc<RefCell<Vec<Heard>>>, jobs: Rc<RefCell<Vec<Job>>>, passes: usize, reading: Duration }
impl Whole {
    fn new(languages: &[&str], wake: Option<&str>, heard_as: &[String]) -> Whole {
        let folder = folder("WINDFALL_PACKS");
        let (told, jobs) = (Rc::<RefCell<Vec<Heard>>>::default(), Rc::<RefCell<Vec<Job>>>::default());
        let (t, j) = (told.clone(), jobs.clone());
        let mut core = Core::new(Box::new(move |h| if !matches!(h, Heard::Level(_)) { t.borrow_mut().push(h) }), Box::new(move |job| j.borrow_mut().push(job)), Box::new(|_| ()));
        let vad = tinyasr::Vad::from_onnx(&std::fs::read(folder.join(packs::VAD)).unwrap()).unwrap();
        let mut s = tinyasr::VadState::new();
        core.set_voice(Box::new(move |x| match x { Some(x) => vad.chunk(&mut s, x), None => { s = tinyasr::VadState::new(); 0.0 } }));
        (core.wake, core.heard_as) = (wake.map(String::from), heard_as.to_vec());
        let mut reader = Reader::new();
        reader.asked(Ask::Ways(folder, languages.iter().map(|l| l.to_string()).collect(), wake.map(String::from), Vec::new()), &|_| ());
        Whole { core, reader, told, jobs, passes: 0, reading: Duration::ZERO }
    }
    fn hear(&mut self, x: &[f32]) {
        for x in x.chunks(RATE / 100) {
            self.core.hear(x);
            loop {
                let Some(job) = self.jobs.borrow_mut().pop() else { break };
                let (done, t) = (RefCell::new(None), Instant::now());
                let what = (job.kind, job.sound.len() as f32 / RATE as f32);
                self.reader.asked(Ask::Job(job), &|d| *done.borrow_mut() = Some(d));
                self.passes += 1;
                self.reading += t.elapsed();
                if std::env::var_os("WINDFALL_EACH").is_some() { println!("PASS {:?} of {:.2} s took {} ms", what.0, what.1, t.elapsed().as_millis()); }
                if let Some(d) = done.into_inner() { self.core.found(d); }
            }
        }
    }
    /// From quiet to quiet.
    fn all(&mut self, l: Listen, x: &[f32]) -> Vec<Heard> {
        self.told.borrow_mut().clear();
        self.core.set_listen(l);
        self.hear(&hiss(0.4)); self.hear(x); self.hear(&hiss(1.6));
        self.core.set_listen(Listen::Off);
        self.told.borrow_mut().drain(..).collect()
    }
}
fn folder(name: &str) -> PathBuf { std::env::var_os(name).map(PathBuf::from).unwrap_or_else(|| panic!("{name} names no folder")) }
fn hiss(s: f32) -> Vec<f32> { let mut n = 7u32; (0..(s * RATE as f32) as usize).map(|_| { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); ((n >> 8) as f32 / (1 << 23) as f32 - 1.0) * 0.0006 }).collect() }
fn files(d: &std::path::Path) -> Vec<PathBuf> { let mut f: Vec<PathBuf> = std::fs::read_dir(d).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect()).unwrap_or_default(); f.sort(); f }

/// Ten people say the phrase and then something; with and without having tried it out before.
#[test]
#[ignore = "takes minutes and needs the packs"]
fn wakes() {
    let cases = [("en", "Hey Windfall", "open the calculator."), ("sv", "Hej Windfall", "öppna kalkylatorn."), ("fr", "Dis Windfall", "ouvre la calculatrice."), ("de", "Hallo Computer", "öffne den Rechner."), ("es", "Oye Ventura", "abre la calculadora."), ("en", "Jarvis", "what is on my calendar today?"), ("fi", "Hei Tuuli", "avaa laskin.")];
    for (l, phrase, then) in cases {
        let (mut plain, mut tried, mut whole, mut late, mut said_as) = (0, 0, 0, Vec::new(), Vec::new());
        for who in 0..10 {
            let mut voice = Supertonic::open(&folder("WINDFALL_PACKS"), 4, who).unwrap();
            let mut say = |t: &str| { let (x, rate) = voice.speak(t, l).unwrap(); let x = to_rate(&x, rate, RATE); let l = loud(&x).max(1e-4); x.iter().map(|v| v * 0.05 / l).collect::<Vec<f32>>() };
            let (alone, all) = (say(&format!("{phrase}.")), say(&format!("{phrase}, {then}")));
            let woke = |t: &[Heard]| t.contains(&Heard::Woken);
            let mut ear = Whole::new(&[l], Some(phrase), &[]);
            let told = ear.all(Listen::Wake, &all);
            if woke(&told) { plain += 1; late.push(told.len()); }
            // As the settings do it: said twice, and what was written is kept.
            let heard: Vec<String> = (0..2).filter_map(|i| { let x: Vec<f32> = alone.iter().map(|v| v * (1.0 - i as f32 * 0.5)).collect(); ear.all(Listen::Phrase, &x).into_iter().find_map(|h| if let Heard::Whole { text, .. } = h { Some(text) } else { None }) }).collect();
            said_as.push(heard.first().cloned().unwrap_or_default());
            let mut ear = Whole::new(&[l], Some(phrase), &heard);
            let told = ear.all(Listen::Wake, &all);
            if woke(&told) { tried += 1; }
            if told.iter().any(|h| matches!(h, Heard::Whole { text, .. } if crate::phrase::apart(&crate::phrase::bare(text), &crate::phrase::bare(then)) < 0.2)) { whole += 1; }
        }
        println!("{l} \"{phrase}\": woken {plain} of 10 at once, {tried} after trying it out, and what came after it was whole {whole} times; written as {said_as:?}");
    }
}
/// How often talk that is not for us wakes it: WINDFALL_CLIPS has a folder for each language.
#[test]
#[ignore = "takes minutes and needs the packs and clips"]
fn wakes_by_mistake() {
    let clips = folder("WINDFALL_CLIPS");
    let phrases = [("en", "Hey Windfall"), ("sv", "Hej Windfall"), ("fr", "Dis Windfall"), ("de", "Hallo Computer"), ("es", "Oye Ventura"), ("fi", "Hei Tuuli"), ("it", "Ciao Marco"), ("pl", "Hej Kasia"), ("nl", "Hoi Emma"), ("da", "Hej Emma")];
    let only = std::env::var("WINDFALL_TRY").unwrap_or_default();
    for (l, phrase) in phrases.iter().filter(|p| only.is_empty() || only.split(',').any(|o| o == p.0)) {
        for phrase in [*phrase, "Computer", "Jarvis"] {
            let (mut ear, mut woken, mut seconds, start) = (Whole::new(&[l], Some(phrase), &[]), Vec::new(), 0.0, Instant::now());
            for f in files(&clips.join(l)) {
                let x = read_wav(&f).unwrap();
                seconds += x.len() as f32 / RATE as f32;
                for h in ear.all(Listen::Wake, &x) { if h == Heard::Woken { woken.push(f.file_stem().unwrap().to_string_lossy().into_owned()); } }
            }
            println!("{l} \"{phrase}\": {:.0} min of talk, woken {} times by mistake {woken:?}, {} passes that took {:.1} s, all took {:.1} s", seconds / 60.0, woken.len(), ear.passes, ear.reading.as_secs_f32(), start.elapsed().as_secs_f32());
        }
    }
}
/// What it writes of the clips of one language (WINDFALL_TRY, the first of the languages chosen), and how long the last pass took: to be held against what was said.
#[test]
#[ignore = "takes minutes and needs the packs and clips"]
fn writes() {
    let (clips, languages) = (folder("WINDFALL_CLIPS"), std::env::var("WINDFALL_TRY").unwrap_or("sv".into()));
    let languages: Vec<&str> = languages.split(',').collect();
    let mut ear = Whole::new(&languages, None, &[]);
    // The large file is opened on the side: here it is waited for.
    ear.reader.asked(Ask::Warm(true), &|_| ());
    std::thread::sleep(Duration::from_secs(if packs::exact_for(languages[0], &folder("WINDFALL_PACKS")).is_some() { 12 } else { 0 }));
    let n = std::env::var("WINDFALL_MANY").ok().and_then(|n| n.parse().ok()).unwrap_or(30);
    for f in files(&clips.join(std::env::var("WINDFALL_SET").unwrap_or(languages[0].into()))).into_iter().take(n) {
        ear.reading = Duration::ZERO;
        let told = ear.all(Listen::Talk, &read_wav(&f).unwrap());
        let text: Vec<String> = told.iter().filter_map(|h| if let Heard::Whole { text, .. } = h { Some(text.clone()) } else { None }).collect();
        println!("WROTE\t{}\t{}\t{}", f.file_name().unwrap().to_string_lossy(), text.join(" "), ear.reading.as_millis());
    }
}
/// Files that came broken, though their sums are looked at before they count as there: an error or nonsense is right, a panic is not. To be run with `--release`:
/// there numbers may overflow, as they do in what is only arithmetic.
#[test]
#[ignore = "takes minutes and needs the packs"]
fn stands_broken_files() {
    let (folder, sound) = (folder("WINDFALL_PACKS"), hiss(1.0).iter().map(|v| v * 100.0).collect::<Vec<f32>>());
    let threads = tinyasr::Threads::new(4);
    let mut n = 1u32;
    let mut any = move |most: usize| { n ^= n << 13; n ^= n >> 17; n ^= n << 5; n as usize % most.max(1) };
    let mut wrong = Vec::new();
    for (name, tries) in [(packs::VAD, 300), (packs::LID, 300), ("en-ru-uk.tzf", 300)] {
        let good = std::fs::read(folder.join(name)).unwrap();
        for i in 0..tries {
            let mut b = good.clone();
            // The beginning says how the rest is to be read, so most of it goes there.
            match i % 3 { 0 => b.truncate(any(good.len())), 1 => for _ in 0..3 { let at = any(4000); b[at] = any(256) as u8; }, _ => for _ in 0..40 { let at = any(good.len()); b[at] = any(256) as u8; } }
            let (threads, sound) = (&threads, &sound);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match name {
                packs::VAD => if let Ok(v) = tinyasr::Vad::from_onnx(&b) { let mut s = tinyasr::VadState::new(); for x in sound.as_chunks::<512>().0 { v.chunk(&mut s, x); } },
                packs::LID => if let Ok(m) = tinyasr::lid::Model::from_bytes(&b) { m.among(&m.predict(sound), &["en", "sv"]); },
                _ => if let Ok(m) = tinyasr::Recognizer::from_bytes(&b) { threads.with(&Default::default(), || if let Some(e) = m.encode(sound, m.language("en").unwrap_or(0), false) { m.words(&e, 4, None, 0.0); }); },
            }));
            if r.is_err() { wrong.push((name, i)); }
        }
    }
    assert!(wrong.is_empty(), "{} fell: {wrong:?}", wrong.len());
}
/// Names that a recogniser cannot know, said by five voices: how many come out right when they are among many that are likely now, and how often one of these
/// is written where something else was said.
#[test]
#[ignore = "takes minutes and needs the packs"]
fn names_that_are_likely() {
    let names = ["Quillmark", "Tavendra", "Nordbrisa", "Paperflux", "Zentrolith", "Kivibase", "Ormadesk", "Lumenora", "Brackwater Ledger", "Sofia Lindqvarn", "Tomasz Wrzos", "Pim van der Hoeck"];
    let plain = ["Open the settings and turn on the night light.", "Move the window to the left side.", "What is written in the last letter?", "Close all of them, please.", "Paste it below the picture."];
    let many: Vec<String> = names.iter().map(|n| n.to_string()).chain((0..188).map(|i| { let part = |k: usize| ["bra", "ven", "tor", "lis", "mek", "dur", "fal", "nor", "pix", "gan", "sel", "rum"][k % 12]; format!("{}{}{}", part(i), part(i / 12 + 3 * i), part(i * 5 + 1)).split_at(1).0.to_uppercase() + &format!("{}{}{}", part(i), part(i / 12 + 3 * i), part(i * 5 + 1))[1..] })).collect();
    for likely in [Vec::new(), names.iter().map(|n| n.to_string()).collect(), many] {
        let mut ear = Whole::new(&["en"], None, &[]);
        ear.reader.asked(Ask::Likely(likely.clone()), &|_| ());
        let (mut right, mut wrong, mut took) = (0, Vec::new(), Duration::ZERO);
        for who in 0..5 {
            let mut voice = Supertonic::open(&folder("WINDFALL_PACKS"), 4, who).unwrap();
            let mut say = |t: &str| { let (x, rate) = voice.speak(t, "en").unwrap(); to_rate(&x, rate, RATE) };
            let mut hear = |x: &[f32]| { ear.reading = Duration::ZERO; let t = ear.all(Listen::Talk, x); took += ear.reading; t.into_iter().filter_map(|h| if let Heard::Whole { text, .. } = h { Some(text) } else { None }).collect::<Vec<_>>().join(" ") };
            for n in names { let text = hear(&say(&format!("Switch to {n}."))); if crate::phrase::bare(&text).contains(&crate::phrase::bare(n)) { right += 1; } }
            for p in plain { let text = hear(&say(p)); if likely.iter().any(|n| !p.contains(n.as_str()) && text.contains(n.as_str())) { wrong.push(text); } }
        }
        println!("{} likely: {right} of {} names right, {} plain sentences with one that was not said {wrong:?}, reading {} ms for each", likely.len(), names.len() * 5, wrong.len(), took.as_millis() / (5 * 17));
    }
}
