//! Making sound of text: our own voice (Supertonic 3), and Windows' own where that is not here or does not know the language.
use crate::ort::{In, Model, Ort};
use crate::packs;
use std::path::Path;
use std::time::{Duration, Instant};
use wf_base::json::Json;
use windows::Win32::Globalization::{NormalizationKD, NormalizeString};

pub trait Speaker {
    /// The sound of one sentence and its rate.
    fn speak(&mut self, text: &str, language: &str) -> Result<(Vec<f32>, usize), String>;
}

/// Four models one after the other: how long it will be, what is to be said, how it sounds (made out of noise in a few steps), and the sound itself.
pub struct Supertonic { length: Model, text: Model, step: Model, sound: Model, letters: Vec<i32>, /** The two halves of the person's voice, and their shapes. */ manner: (Vec<f32>, [i64; 3]), pace: (Vec<f32>, [i64; 3]), rate: usize, piece: usize, depth: usize }
const LANGUAGES: [&str; 24] = ["bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk"];
/// More steps sound no better to the recogniser that listened, and fewer lose words.
const STEPS: usize = 5;
const SPEED: f32 = 1.05;
impl Supertonic {
    pub fn speaks(language: &str) -> bool { LANGUAGES.contains(&language) }
    /// `which` of its ten voices.
    pub fn open(folder: &Path, threads: usize, which: usize) -> Result<Supertonic, String> {
        let ort = Ort::load(&folder.join(packs::RUNTIME))?;
        let folder = folder.join(packs::VOICE);
        let read = |n: &str| std::fs::read(folder.join(n)).map_err(|e| format!("{n}: {e}"));
        let settings = Json::parse(&String::from_utf8_lossy(&read("tts.json")?)).map_err(|_| "the settings of the voice cannot be read")?;
        let number = |a: &str, b: &str| settings.get(a).get(b).int().filter(|n| (1..1 << 20).contains(n)).map(|n| n as usize).ok_or(format!("{a}.{b} is missing"));
        let (rate, squeezed) = (number("ae", "sample_rate")?, number("ttl", "chunk_compress_factor")?);
        let voice = read("voice.bin")?;
        let head: Vec<i64> = voice.as_chunks::<8>().0.iter().take(6).map(|b| i64::from_le_bytes(*b)).collect();
        let [voices, a, b, _, c, d] = head[..] else { return Err("the voice is broken".into()) };
        if [voices, a, b, c, d].iter().any(|n| !(1..1 << 16).contains(n)) { return Err("the voice is broken".into()); }
        let which = which.min(voices as usize - 1);
        let numbers = |from: usize, n: usize| voice.get(from + which * n * 4..from + (which + 1) * n * 4).map(|b| b.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect::<Vec<f32>>()).ok_or("the voice is broken");
        let model = |n: &str| Model::open(&ort, &folder.join(n), threads);
        Ok(Supertonic {
            letters: read("unicode_indexer.bin")?.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b)).collect(),
            manner: (numbers(48, (a * b) as usize)?, [1, a, b]), pace: (numbers(48 + (voices * a * b * 4) as usize, (c * d) as usize)?, [1, c, d]),
            length: model("duration_predictor.int8.onnx")?, text: model("text_encoder.int8.onnx")?, step: model("vector_estimator.int8.onnx")?, sound: model("vocoder.int8.onnx")?,
            rate, piece: number("ae", "base_chunk_size")? * squeezed, depth: number("ttl", "latent_dim")? * squeezed,
        })
    }
}
impl Speaker for Supertonic {
    fn speak(&mut self, text: &str, language: &str) -> Result<(Vec<f32>, usize), String> {
        let ids: Vec<i64> = taken_apart(&format!("<{language}>{}</{language}>", as_it_wants(text))).iter().filter_map(|c| self.letters.get(*c as usize)).filter(|i| **i >= 0).map(|i| i64::from(*i)).collect();
        let n = ids.len() as i64;
        let (ids, there) = (In::I(&ids, &[1, n]), vec![1.0f32; n as usize]);
        let there = In::F(&there, &[1, 1, n]);
        let (manner, pace) = (In::F(&self.manner.0, &self.manner.1), In::F(&self.pace.0, &self.pace.1));
        let seconds = self.length.run(&[ids, pace, there])?.first().copied().unwrap_or(0.0) / SPEED;
        if !(0.05..60.0).contains(&seconds) { return Err(format!("a sentence of {seconds} s")); }
        let said = self.text.run(&[ids, manner, there])?;
        let samples = (seconds * self.rate as f32) as usize;
        let long = samples.div_ceil(self.piece);
        let mut x = noise(self.depth * long);
        let (said_shape, x_shape, whole) = ([1, said.len() as i64 / n, n], [1, self.depth as i64, long as i64], vec![1.0f32; long]);
        for i in 0..STEPS {
            x = self.step.run(&[In::F(&x, &x_shape), In::F(&said, &said_shape), manner, In::F(&whole, &[1, 1, long as i64]), there, In::F(&[i as f32], &[1]), In::F(&[STEPS as f32], &[1])])?;
            if x.len() != self.depth * long { return Err("a step gave something else than it was given".into()); }
        }
        let mut sound = self.sound.run(&[In::F(&x, &x_shape)])?;
        sound.truncate(samples);
        for v in &mut sound { if !v.is_finite() { *v = 0.0; } }
        Ok((sound, self.rate))
    }
}
/// Spread as a bell, and the same each time: what sounded right once always does.
fn noise(n: usize) -> Vec<f32> {
    let mut seed = 1u64;
    let mut next = || { seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15); let x = (seed ^ seed >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9); let x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB); ((x ^ x >> 31) >> 40) as f32 / (1u64 << 24) as f32 };
    (0..n).map(|_| (-2.0 * (1.0 - next()).max(1e-7).ln()).sqrt() * (std::f32::consts::TAU * next()).cos()).collect()
}
/// Signs that it was not taught become some that it was, as its makers do it. It wants a mark at the end.
fn as_it_wants(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    for c in text.chars() {
        match c {
            '–' | '—' | '\u{2010}' | '\u{2011}' => out.push('-'),
            '“' | '”' | '„' | '«' | '»' => out.push('"'),
            '‘' | '’' | '´' | '`' => out.push('\''),
            '@' => out.push_str(" at "),
            '_' | '[' | ']' | '|' | '/' | '#' | '*' | '→' | '←' | '\\' | '~' | '^' | '<' | '>' | '{' | '}' => out.push(' '),
            '\u{2600}'..='\u{27BF}' | '\u{FE00}'..='\u{FE0F}' | '\u{10000}'.. | '©' | '®' | '™' => {}
            c => out.push(c),
        }
    }
    let mut out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    for m in [",", ".", "!", "?", ";", ":"] { out = out.replace(&format!(" {m}"), m); }
    if !out.ends_with(['.', '!', '?', ';', ':', ',', '\'', '"', ')', '…']) { out.push('.'); }
    out
}
/// Accents stand on their own there: "å" is an "a" and a ring.
fn taken_apart(text: &str) -> Vec<u16> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut out = vec![0u16; wide.len() * 6 + 32];
    // SAFETY: both pieces are told with their lengths.
    let n = unsafe { NormalizeString(NormalizationKD, &wide, Some(&mut out)) };
    if n > 0 { out.truncate(n as usize); out } else { wide }
}

/// The voices that are part of Windows. Which languages there are depends on what the person has added.
#[derive(Default)]
pub struct Native { it: Option<windows::Media::SpeechSynthesis::SpeechSynthesizer> }
impl Speaker for Native {
    fn speak(&mut self, text: &str, language: &str) -> Result<(Vec<f32>, usize), String> { self.make(text, language).map_err(|e| e.message())?.ok_or_else(|| NO_VOICE.to_string()) }
}
pub const NO_VOICE: &str = "Windows has no voice for this language";
impl Native {
    fn make(&mut self, text: &str, language: &str) -> windows::core::Result<Option<(Vec<f32>, usize)>> {
        use windows::Media::SpeechSynthesis::SpeechSynthesizer;
        let is = |tag: &windows::core::HSTRING| { let tag = tag.to_string_lossy().to_lowercase(); let l = tag.split('-').next().unwrap_or(""); l == language || language == "no" && matches!(l, "nb" | "nn") };
        // The one that the person chose, when it speaks the language.
        let own = SpeechSynthesizer::DefaultVoice().ok().filter(|v| v.Language().is_ok_and(|l| is(&l)));
        let Some(voice) = own.or_else(|| SpeechSynthesizer::AllVoices().ok()?.into_iter().find(|v| v.Language().is_ok_and(|l| is(&l)))) else { return Ok(None) };
        if self.it.is_none() { self.it = Some(SpeechSynthesizer::new()?); }
        let Some(it) = &self.it else { return Ok(None) };
        it.SetVoice(&voice)?;
        let stream = in_time!(it.SynthesizeTextToStreamAsync(&windows::core::HSTRING::from(text))?);
        let n = stream.Size()?.min(200 << 20) as u32;
        let from = windows::Storage::Streams::DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        in_time!(from.LoadAsync(n)?);
        let mut b = vec![0u8; from.UnconsumedBufferLength()? as usize];
        from.ReadBytes(&mut b)?;
        let _ = from.Close();
        let _ = stream.Close();
        Ok(crate::sound::of_wav(&b))
    }
}
/// What Windows does on the side: waited for, but not for ever.
macro_rules! in_time { ($it:expr) => {{
    let (it, start) = ($it, Instant::now());
    while it.Status()? == windows::Foundation::AsyncStatus::Started { if start.elapsed() > Duration::from_secs(8) { let _ = it.Cancel(); return Err(windows::Win32::Foundation::ERROR_TIMEOUT.into()); } wf_base::stop::rest(Duration::from_millis(3)); }
    it.GetResults()?
}} }
use in_time;

/// The language of a text by its small words, among these: the first of them when it cannot be told.
pub fn language_of<'a>(text: &str, among: &'a [String]) -> &'a str {
    const SMALL: [(&str, &str); 25] = [
        ("en", "the and is to of you it that for with this was are have not what"), ("sv", "och är att det jag har på som en för inte av till med den du"), ("no", "og er å det jeg har på som en for ikke av til med den ikkje"), ("da", "og er at det jeg har på som en for ikke af til med den blev"),
        ("fi", "ja on ei se että olen ovat mutta kun niin myös tämä minä sinun"), ("de", "und ist das der die ich nicht ein zu mit den auf es sie habe"), ("nl", "en is het de een ik niet van te dat met op zijn je heb"), ("fr", "et est le la les un une je ne pas que des en pour il vous"),
        ("es", "y es el la los un una que no de en por para con se está"), ("it", "e è il la un una che non di per sono con ho del più si"), ("pt", "e é o a os um uma que não de em para com está você do"), ("ro", "și este nu că în o un de la pe am cu sunt pentru mai să"),
        ("pl", "i jest nie że się na w to z do jak ale co mam dla"), ("cs", "a je to že se na v ne s jsem ale jak pro co už"), ("sk", "a je to že sa na v nie s som ale ako pre čo už"), ("hu", "és egy nem hogy az a van meg ez is de volt már csak"),
        ("hr", "i je da se na u ne to su sam za što ali od kao"), ("sl", "in je da se na v ne to so sem za kaj ali od kot"), ("bg", "и е да се на в не то са съм за какво но от като"), ("el", "και είναι το η ο να δεν που με για την του στο από θα"),
        ("et", "ja on ei see et ma ta kui aga oma mis ning olen välja"), ("lv", "un ir ka es nav to ar par no uz bet kā viņš šis tas"), ("lt", "ir yra kad tai ne aš su bet į iš kaip buvo ar per"), ("ru", "и это не что в на я с он как но по из у все"), ("uk", "і це не що в на я з він як але та до у є"),
    ];
    let words = wf_base::text::words(text);
    let score = |l: &str| SMALL.iter().find(|s| s.0 == l).map_or(0, |s| words.iter().filter(|w| s.1.split(' ').any(|k| k == *w)).count());
    let mut best: (&str, usize) = (among.first().map_or("en", String::as_str), 0);
    for l in among { let n = score(l); if n > best.1 { best = (l, n); } }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;
    /// With the library and the four models as they are fetched, in the folder that WINDFALL_PACKS names: each of them gives numbers of the kind that is believed. Nothing is heard.
    #[test]
    fn our_own_voice_speaks_and_a_model_that_is_cut_off_is_refused() {
        let Some(d) = std::env::var_os("WINDFALL_PACKS").map(std::path::PathBuf::from).filter(|d| packs::voice_is_here(d)) else { println!("not tried: WINDFALL_PACKS names no folder with our own voice"); return };
        let mut v = Supertonic::open(&d, 2, 0).unwrap();
        for (text, language) in [("The file is in your downloads.", "en"), ("Filen ligger bland dina hämtade filer.", "sv")] {
            let (x, rate) = v.speak(text, language).unwrap();
            let (long, loud) = (x.len() as f32 / rate as f32, x.iter().fold(0.0f32, |m, v| m.max(v.abs())));
            assert!((0.8..8.0).contains(&long) && (0.02..2.0).contains(&loud), "{language}: {long} s, {loud}");
        }
        drop(v);
        let half = std::env::temp_dir().join(format!("wf-cut-{}", std::process::id()));
        std::fs::create_dir_all(half.join(packs::VOICE)).unwrap();
        std::fs::copy(d.join(packs::RUNTIME), half.join(packs::RUNTIME)).unwrap();
        for f in std::fs::read_dir(d.join(packs::VOICE)).unwrap().flatten() { std::fs::copy(f.path(), half.join(packs::VOICE).join(f.file_name())).unwrap(); }
        for n in ["duration_predictor.int8.onnx", "voice.bin", "unicode_indexer.bin"] {
            let f = half.join(packs::VOICE).join(n);
            let b = std::fs::read(&f).unwrap();
            std::fs::write(&f, &b[..b.len() / 2]).unwrap();
            let r = Supertonic::open(&half, 2, 9).and_then(|mut v| v.speak("The file is in your downloads.", "en"));
            println!("{n}: {:?}", r.as_ref().map(|x| x.0.len()));
            assert!(r.is_err() || n == "unicode_indexer.bin", "{n}");
            std::fs::write(&f, b).unwrap();
        }
        let _ = std::fs::remove_dir_all(half);
    }
    #[test]
    fn signs_become_some_it_knows() {
        assert_eq!(as_it_wants("**Klart** – se “filen” , den\nligger på C:/tmp ☂"), "Klart - se \"filen\", den ligger på C: tmp.");
        assert_eq!(taken_apart("å"), [0x61, 0x30A]);
        let mean = noise(20_000).iter().sum::<f32>() / 20_000.0;
        assert!(mean.abs() < 0.02, "{mean}");
        let two = noise(20_000).iter().map(|x| x * x).sum::<f32>() / 20_000.0;
        assert!((two - 1.0).abs() < 0.03, "{two}");
    }
    #[test]
    fn a_language_is_known_by_its_small_words() {
        let among: Vec<String> = ["sv", "en", "de", "uk", "ru"].map(String::from).into();
        for (t, l) in [("Jag har öppnat filen och den är klar", "sv"), ("I have opened the file and it is done", "en"), ("Das ist nicht die Datei", "de"), ("Это не файл", "ru"), ("Це не той файл, що був", "uk"), ("Notepad", "sv")] { assert_eq!(language_of(t, &among), l, "{t}"); }
    }
}
