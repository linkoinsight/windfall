//! What is fetched: which files, from where, with which sums. A new language or a better file is a new row here.
use crate::{Pack, What};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use wf_base::net::{self, Request};
use wf_base::stop::Stop;
use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows::Win32::Storage::FileSystem::{FILE_FLAG_DELETE_ON_CLOSE, GetDiskFreeSpaceExW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

enum How {
    Plain,
    Gz,
    /// Packed in the middle of a zip far away, from this byte on: the rest of it is not fetched.
    Slice(u64),
    /// Of a .tar.gz these files, with their sizes, into a folder of that name.
    Tar(&'static [(&'static str, u64)]),
}
/// `bytes` and `sum` are of what is fetched, `full` is how large it is here.
pub struct File { pub name: &'static str, url: &'static str, pub bytes: u64, sum: &'static str, pub full: u64, how: How }
struct Row { id: &'static str, languages: &'static [&'static str], what: What, files: &'static [&'static File] }

macro_rules! tiny { ($name:literal, $gz:literal, $bytes:literal, $sum:literal, $full:literal) => { File { name: $name, url: concat!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/", $gz), bytes: $bytes, sum: $sum, full: $full, how: How::Gz } } }
macro_rules! super3 { ($name:literal, $bytes:literal, $sum:literal) => { &File { name: concat!("supertonic-3/", $name), url: concat!("https://huggingface.co/csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11/resolve/cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4/", $name), bytes: $bytes, sum: $sum, full: $bytes, how: How::Plain } } }
macro_rules! exact { ($name:literal, $url:literal, $bytes:literal, $sum:literal) => { &File { name: $name, url: $url, bytes: $bytes, sum: $sum, full: $bytes, how: How::Plain } } }

pub const VAD: &str = "silero_vad.onnx";
pub const LID: &str = "tinylid.bin";
pub const RUNTIME: &str = "onnxruntime-1.32.dll";
pub const VOICE: &str = "supertonic-3";
pub const TRANSCRIBE: &str = "transcribe-0.6.0";
pub const EXACT_THREADS: i32 = 4;
/// Copies of all of them, for when one is no longer where its maker had put it.
const OURS: &str = "https://github.com/linkoinsight/windfall/releases/download/speech-1";
static SILERO: File = tiny!("silero_vad.onnx", "silero_vad.onnx.gz", 1_936_861, "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13", 2_204_103);
static TINYLID: File = tiny!("tinylid.bin", "tinylid.bin.gz", 3_877_996, "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876", 4_443_098);
/// Of every pack that hears; the second only where there is something to choose.
static HELPERS: [&File; 2] = [&SILERO, &TINYLID];
/// Microsoft's own, out of its package for Python: the only official one of which a part can be fetched (7.9 of 17 MB; the others are 80 MB and more).
// What came is compared with `sum` before it is unpacked. That says more than a look at Microsoft's signature would: it is this library in this version, and no other of the many
// that they have signed. Afterwards only its size is looked at. Whoever can write in the person's own folder can change the program that runs there too (docs/PROGRAM.md, 12).
static ORT: File = File { name: "onnxruntime-1.32.dll", url: "https://files.pythonhosted.org/packages/da/50/bcc038601b4c044f07925ac11dc04e8ad4bbea87db9b4b3a2ac0823c6ddb/onnxruntime-1.32.0-cp314-cp314-win_amd64.whl", bytes: 7_876_109, sum: "d84a663a4095638c58978e3f0d3c0cf43be2406dd936084cb5e97b570cd5b071", full: 22_668_600, how: How::Slice(48_473) };
static ENGINE: File = File { name: "transcribe-0.6.0", url: "https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-windows-x86_64-cpu-vulkan.tar.gz", bytes: 18_044_508, sum: "d30604227513b5b6545544940806379b5d4e2349efd47265d4db6611cdab453f", full: 0, how: How::Tar(&[
    ("transcribe.dll", 2_636_288), ("ggml.dll", 61_440), ("ggml-base.dll", 712_192), ("ggml-cpu-x64.dll", 862_208), ("ggml-cpu-sse42.dll", 861_184), ("ggml-cpu-sandybridge.dll", 1_094_144), ("ggml-cpu-haswell.dll", 1_116_160),
    ("ggml-cpu-alderlake.dll", 1_114_624), ("ggml-cpu-skylakex.dll", 1_232_896), ("ggml-cpu-cannonlake.dll", 1_232_896), ("ggml-cpu-cascadelake.dll", 1_235_456), ("ggml-cpu-icelake.dll", 1_235_456)]) };

/// The order counts where a language is in two: English on its own is heard best by the first.
static ROWS: &[Row] = &[
    Row { id: "en-ru-uk", languages: &["en", "ru", "uk"], what: What::Hears, files: &[&tiny!("en-ru-uk.tzf", "en-ru-uk.tzf.gz", 33_400_935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53", 38_257_705)] },
    Row { id: "en-es-it-pt", languages: &["en", "es", "it", "pt"], what: What::Hears, files: &[&tiny!("en-es-it-pt.tzf", "en-es-it-pt.tzf.gz", 32_201_841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20", 36_923_569)] },
    Row { id: "nl-sv-no-da-is-af", languages: &["sv", "no", "da", "nl"], what: What::Hears, files: &[&tiny!("nl-sv-no-da-is-af.tzf", "nl-sv-no-da-is-af.tzf.gz", 38_278_216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", 42_774_575)] },
    Row { id: "fr-de", languages: &["de", "fr"], what: What::Hears, files: &[&tiny!("fr-de.tzf", "fr-de.tzf.gz", 32_274_593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", 37_013_290)] },
    Row { id: "hu-fi-et", languages: &["fi", "hu", "et"], what: What::Hears, files: &[&tiny!("hu-fi-et.tzf", "hu-fi-et.tzf.gz", 37_774_766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", 42_240_304)] },
    Row { id: "pl-cs-sk", languages: &["pl", "cs", "sk"], what: What::Hears, files: &[&tiny!("pl-cs-sk.tzf", "pl-cs-sk.tzf.gz", 31_813_763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd", 39_697_123)] },
    Row { id: "bg-sr-hr-bs-sl-mk", languages: &["hr", "sl", "bg"], what: What::Hears, files: &[&tiny!("bg-sr-hr-bs-sl-mk.tzf", "bg-sr-hr-bs-sl-mk.tzf.gz", 36_792_910, "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189", 41_178_617)] },
    Row { id: "ro-sq", languages: &["ro"], what: What::Hears, files: &[&tiny!("ro-sq.tzf", "ro-sq.tzf.gz", 36_809_390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", 41_175_750)] },
    Row { id: "el", languages: &["el"], what: What::Hears, files: &[&tiny!("el.tzf", "el.tzf.gz", 35_845_004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", 40_113_843)] },
    Row { id: "lt-lv", languages: &["lv", "lt"], what: What::Hears, files: &[&tiny!("lt-lv.tzf", "lt-lv.tzf.gz", 36_807_639, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991", 41_175_992)] },
    // Nothing small hears Maltese.
    Row { id: "parakeet-ultra", languages: &["mt"], what: What::HearsExactly, files: &[&ENGINE, exact!("parakeet-ultra.gguf", "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/a1539be1b849ea7463b88343e5277b373d0c4ea9/parakeet-ultra-Q4_K_M.gguf", 486_280_096, "c69b7a5f9071a7afd8a1818ef7ae542c386c4b01ed0cac380c19a99947646bf9")] },
    Row { id: "supertonic-3", languages: &["en", "sv", "da", "fi", "de", "nl", "fr", "es", "it", "pt", "ro", "pl", "cs", "sk", "hu", "hr", "sl", "bg", "el", "et", "lv", "lt", "ru", "uk"], what: What::Speaks, files: &[&ORT,
        super3!("tts.json", 8253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09"), super3!("unicode_indexer.bin", 262_144, "8402ca48e5189a8950138580b0fff64db6f072f24ac07cd54ba8b2fbb9883b30"),
        super3!("voice.bin", 517_168, "67d5209b0ee8ce6c74105ffbe12fe6a7628aea3b4ba2fcb308a4a67938a93ce8"), super3!("duration_predictor.int8.onnx", 3_700_147, "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db"),
        super3!("vocoder.int8.onnx", 25_991_073, "e923d60f53f95eb1ce235f1dc33ec56d9c057823c96fa6f8acf98f32b0da6152"), super3!("text_encoder.int8.onnx", 36_416_150, "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff"),
        super3!("vector_estimator.int8.onnx", 78_400_833, "20cd86fa5c6effedfda0e7cffe5b0569ca401c440a0c3a1d72bf39286c0db3fd")] },
];

/// Left over for everybody else: a disk that is full to the last byte stops more than us.
const SPARE: u64 = 50 << 20;
/// Why a file did not come.
#[derive(Debug, Clone, PartialEq)]
pub enum Why { /** So many bytes more are needed on the disk. */ Full(u64), Other(String) }
impl std::fmt::Display for Why { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { match self { Why::Full(n) => write!(f, "the disk is too full, {n} bytes more are needed"), Why::Other(why) => f.write_str(why) } } }
/// How many bytes are missing before so many can be written into this folder. None when there is room, or when Windows does not say.
pub fn lacks(folder: &Path, bytes: u64) -> Option<u64> {
    // On a new computer there is no folder of ours yet.
    let there = folder.ancestors().find(|p| p.is_dir())?;
    let mut free = 0;
    // SAFETY: the path ends with a zero and lives as long as the call, and Windows writes into `free` alone.
    unsafe { GetDiskFreeSpaceExW(&crate::exact::of_path(there), Some(&mut free), None, None) }.ok()?;
    bytes.saturating_add(SPARE).checked_sub(free).filter(|n| *n > 0)
}
/// What has to be free for those of them that are not here. Of one after the other what came packed lies beside what is made of it for a moment; what has come already is not needed again.
pub fn room_for(files: &[&File], folder: &Path) -> u64 {
    let (mut stays, mut beside, mut has) = (0, 0, 0);
    for f in files.iter().filter(|f| !f.is_here(folder)) {
        stays += match f.how { How::Tar(all) => all.iter().map(|a| a.1).sum(), _ => f.full };
        if matches!(f.how, How::Gz | How::Tar(_)) { beside = f.bytes.max(beside); }
        has += std::fs::metadata(folder.join(f.name).with_added_extension("fetch.part")).map_or(0, |m| m.len());
    }
    (stays + beside).saturating_sub(has)
}

fn is(p: &Path, size: u64) -> bool { std::fs::metadata(p).is_ok_and(|m| m.len() == size) }
impl File {
    pub fn is_here(&self, folder: &Path) -> bool { let p = folder.join(self.name); match self.how { How::Tar(all) => all.iter().all(|(n, size)| is(&p.join(n), *size)), _ => is(&p, self.full) } }
    /// Its maker may move it or take it away one day: then it comes from where our own versions lie. What it has to be is the same, by its sum.
    pub fn fetch(&self, folder: &Path, stop: &Stop, each: &mut dyn FnMut(u64)) -> Result<(), Why> {
        let lacks = || lacks(folder, room_for(&[self], folder));
        if let Some(n) = lacks() { return Err(Why::Full(n)); }
        let Err(why) = self.fetch_from(self.url, folder, stop, each) else { return Ok(()) };
        if stop.is_set() { return Err(Why::Other(why)); }
        // The disk has become full meanwhile: another place helps nobody then, and the half of it would only take what room there is.
        if let Some(n) = lacks() { self.take_away(folder); return Err(Why::Full(n)); }
        self.fetch_from(&self.of_ours(), folder, stop, each).map_err(|_| Why::Other(why))
    }
    /// Every name it has while it is made, and its own.
    fn traces(&self, folder: &Path) -> [PathBuf; 5] { let p = folder.join(self.name); [p.with_added_extension("new"), p.with_added_extension("fetch"), p.with_added_extension("fetch.part"), p.with_added_extension("gone"), p] }
    /// Something of it lies here, whole or not.
    pub fn is_begun(&self, folder: &Path) -> bool { self.traces(folder).iter().any(|p| p.exists()) }
    pub fn take_away(&self, folder: &Path) {
        for p in self.traces(folder) {
            let is_gone = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) }.is_ok();
            // The ear has it open: under another name nobody finds it, and it is taken away the next time.
            if !is_gone && p.extension().is_none_or(|e| e != "gone") && p.exists() { let _ = std::fs::rename(&p, p.with_added_extension("gone")); }
        }
        if let Some(d) = folder.join(self.name).parent().filter(|d| *d != folder) { let _ = std::fs::remove_dir(d); }
    }
    fn of_ours(&self) -> String { format!("{OURS}/{}", self.url.rsplit('/').next().unwrap_or(self.name)) }
    fn fetch_from(&self, url: &str, folder: &Path, stop: &Stop, each: &mut dyn FnMut(u64)) -> Result<(), String> {
        let new = folder.join(self.name).with_added_extension("new");
        let r = self.make(url, folder, &new, stop, each);
        // The half of what was unpacked is of no use to anybody, and may be what fills the disk.
        if r.is_err() { let _ = if new.is_dir() { std::fs::remove_dir_all(&new) } else { std::fs::remove_file(&new) }; }
        r
    }
    /// Nothing counts as there before all of it is right: it is made under another name and moved.
    fn make(&self, url: &str, folder: &Path, new: &Path, stop: &Stop, each: &mut dyn FnMut(u64)) -> Result<(), String> {
        let to = folder.join(self.name);
        let came = to.with_added_extension("fetch");
        if let Some(p) = to.parent() { std::fs::create_dir_all(p).map_err(|e| e.to_string())?; }
        if let How::Slice(from) = self.how {
            let r = Request::get(url).header("Range", &format!("bytes={from}-{}", from + self.bytes - 1));
            let mut b = Vec::with_capacity(self.bytes as usize);
            let a = net::send(&r, stop, &mut |status, more, _| { b.extend_from_slice(more); each(b.len() as u64); status == 206 && b.len() as u64 <= self.bytes }).map_err(|t| t.why)?;
            if a.status != 206 { return Err(format!("it answered {}", a.status)); }
            if wf_base::hash::hex(&wf_base::hash::sha256(&b)) != self.sum { return Err("another file came than the one that was asked for".into()); }
            let mut f = std::fs::File::create(new).map_err(|e| e.to_string())?;
            crate::inflate::unpack(&b[..], &mut f, self.full)?;
        } else {
            net::download(url, &came, Some(self.sum), stop, &mut |n, _| { each(n); true }).map_err(|t| t.why)?;
            let packed = || std::fs::File::open(&came).map_err(|e| e.to_string());
            let done = match self.how {
                How::Gz => std::fs::File::create(new).map_err(|e| e.to_string()).and_then(|mut f| crate::inflate::gunzip(packed()?, &mut f, self.full)).map(|_| ()),
                How::Tar(all) => { let _ = std::fs::remove_dir_all(new); std::fs::create_dir_all(new).map_err(|e| e.to_string())?; crate::inflate::gunzip(packed()?, &mut crate::inflate::Untar::new(|n| { let n = n.rsplit('/').next()?; all.iter().any(|a| a.0 == n).then(|| new.join(n)) }), 1 << 30).map(|_| ()) }
                _ => std::fs::rename(&came, new).map_err(|e| e.to_string()),
            };
            let _ = std::fs::remove_file(&came);
            done?;
        }
        if matches!(self.how, How::Tar(_)) { let _ = std::fs::remove_dir_all(&to); }
        std::fs::rename(new, &to).map_err(|e| e.to_string())?;
        if self.is_here(folder) { Ok(()) } else { Err("the file is not as large as it should be".into()) }
    }
}
impl Row {
    /// With the helpers that these languages want.
    fn all(&self, languages: usize) -> impl Iterator<Item = &'static File> {
        let helpers = match self.what { What::Speaks => 0, _ if languages > 1 => 2, _ => 1 };
        HELPERS.iter().take(helpers).chain(self.files).copied()
    }
}
fn chosen(languages: &[String]) -> Vec<&'static str> { let mut out = Vec::new(); for l in languages { if let Some(l) = LANGUAGES.iter().find(|k| k.eq_ignore_ascii_case(l)) && !out.contains(l) { out.push(*l); } } out }
/// All that Windfall knows.
const LANGUAGES: [&str; 26] = ["en", "sv", "no", "da", "fi", "de", "nl", "fr", "es", "it", "pt", "ro", "pl", "cs", "sk", "hu", "hr", "sl", "bg", "el", "et", "lv", "lt", "ru", "uk", "mt"];

/// What this computer has, in GB: a little less than what is written on it.
pub fn memory() -> f32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `m` says how large it is.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.ullTotalPhys as f32 / (1u64 << 30) as f32 } else { 0.0 }
}
fn rows(languages: &[String], speaks: bool) -> Vec<&'static Row> {
    let l = chosen(languages);
    let of = |what: What| ROWS.iter().filter(move |r| r.what == what);
    // First those that alone hear one of them, then what is still missing.
    let mut out: Vec<&Row> = of(What::Hears).filter(|r| l.iter().any(|l| r.languages.contains(l) && of(What::Hears).filter(|r| r.languages.contains(l)).count() == 1)).collect();
    for l in &l { if !out.iter().any(|r| r.languages.contains(l)) { out.extend(of(What::Hears).find(|r| r.languages.contains(l))); } }
    out.sort_by_key(|r| l.iter().position(|l| r.languages.contains(l)));
    out.extend(of(What::HearsExactly).filter(|r| l.iter().any(|l| r.languages.contains(l))));
    if speaks { out.extend(of(What::Speaks)); }
    out
}
/// What has to be here before these languages are heard, each file once and in the order they are fetched.
pub fn files_for(languages: &[String]) -> Vec<&'static File> {
    let (n, mut out) = (chosen(languages).len(), Vec::<&File>::new());
    for f in rows(languages, false).into_iter().flat_map(|r| r.all(n)) { if !out.iter().any(|o| o.name == f.name) { out.push(f); } }
    out
}
pub fn packs_for(languages: &[String], speaks: bool, folder: &Path) -> Vec<Pack> {
    let n = chosen(languages).len();
    rows(languages, speaks).into_iter().map(|r| {
        let missing: u64 = r.all(n).filter(|f| !f.is_here(folder)).map(|f| f.bytes).sum();
        Pack { id: r.id.into(), languages: r.languages.iter().map(|l| l.to_string()).collect(), what: r.what, bytes: missing, is_here: missing == 0 }
    }).collect()
}
pub fn can_hear(language: &str) -> bool { ROWS.iter().any(|r| r.what != What::Speaks && r.languages.iter().any(|l| l.eq_ignore_ascii_case(language))) }
/// The file that hears a language, when it is there: of these packs the one that hears most of the chosen ones.
pub fn ear_for(language: &str, languages: &[String], folder: &Path) -> Option<&'static str> { rows(languages, false).into_iter().find(|r| r.what == What::Hears && r.languages.contains(&language) && r.files.iter().all(|f| f.is_here(folder))).map(|r| r.files[0].name) }
pub fn exact_for(language: &str, folder: &Path) -> Option<&'static str> { ROWS.iter().find(|r| r.what == What::HearsExactly && r.languages.contains(&language) && r.files.iter().all(|f| f.is_here(folder))).and_then(|r| r.files.last()).map(|f| f.name) }
/// Whether anything is here that hears this language. Maltese only the exact engine does.
pub fn hears(language: &str, languages: &[String], folder: &Path) -> bool { ear_for(language, languages, folder).is_some() || !ROWS.iter().any(|r| r.what == What::Hears && r.languages.contains(&language)) && exact_for(language, folder).is_some() }
pub fn voice_is_here(folder: &Path) -> bool { ROWS.iter().any(|r| r.what == What::Speaks && r.files.iter().all(|f| f.is_here(folder))) }

/// Only one at a time fetches into a folder: the first page, a second one, or Windfall itself when it runs already. Two that went on with the same half
/// of a file would spoil it. Held as long as what this gives is kept; Windows lets go of it also when a program is ended from outside.
pub fn hold(folder: &Path, stop: &Stop) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut refused = 0;
    loop {
        match held(folder) {
            Ok(f) => return Ok(f),
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => {}
            // For a moment after the last one Windows refuses it, until its file is gone. Longer than that, and nothing may be written here.
            Err(e) => { refused += 1; if refused > 40 { return Err(format!("nothing can be written there: {e}")); } }
        }
        if !stop.rest(std::time::Duration::from_millis(50)) { return Err("it was stopped".into()); }
    }
}
/// The same without waiting: None while somebody else has it.
pub fn hold_now(folder: &Path) -> Option<std::fs::File> { held(folder).ok() }
fn held(folder: &Path) -> std::io::Result<std::fs::File> { std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0).open(folder.join("fetching")) }

pub fn get(p: &Pack, folder: &Path, each: &mut dyn FnMut(f32), stop: &Stop) -> Result<(), String> {
    let row = ROWS.iter().find(|r| r.id == p.id).ok_or("there is no such pack")?;
    let missing = |n| row.all(n).filter(|f| !f.is_here(folder)).collect::<Vec<_>>();
    let sum = |f: &[&File]| f.iter().map(|f| f.bytes).sum::<u64>();
    // The finder of languages goes with it only where it was counted: with more than one language.
    let n = if sum(&missing(1)) == p.bytes { 1 } else { 2 };
    // While we wait for our turn somebody else may bring some of it.
    let _held = hold(folder, stop)?;
    let files = missing(n);
    let (all, mut had) = (p.bytes.max(1), p.bytes.saturating_sub(sum(&files)));
    for f in files {
        let _t = wf_base::log::took("voice", "fetching a file");
        f.fetch(folder, stop, &mut |n| each(((had + n) as f32 / all as f32).min(1.0))).map_err(|why| { wf_base::log::note("voice", format!("{} was not fetched: {why}", f.name)); why.to_string() })?;
        had += f.bytes;
    }
    each(1.0);
    Ok(())
}
pub fn tidy(languages: &[String], speaks: bool, folder: &Path) {
    // What somebody else fetches now may be what we would throw away. The next time is soon enough.
    let Some(_held) = hold_now(folder) else { return };
    // Of 0.17, and nothing that we can use: up to 1.2 GB.
    for old in ["kb-whisper-small-sv", "parakeet-tdt-110m-en", "parakeet-tdt-0.6b-v3"] { let p = folder.join(old); if p.is_dir() { let _ = std::fs::remove_dir_all(p); } }
    let n = chosen(languages).len();
    let wanted: Vec<&str> = rows(languages, speaks).iter().flat_map(|r| r.all(n)).map(|f| f.name).collect();
    for f in ROWS.iter().flat_map(|r| r.all(2)).filter(|f| !wanted.contains(&f.name)) { f.take_away(folder); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ids(l: &[&str]) -> Vec<String> { packs_for(&l.iter().map(|l| l.to_string()).collect::<Vec<_>>(), false, Path::new("nowhere")).into_iter().filter(|p| p.what == What::Hears).map(|p| p.id).collect() }
    #[test]
    fn the_fewest_packs() {
        assert_eq!(ids(&["en"]), ["en-ru-uk"]);
        assert_eq!(ids(&["en", "es"]), ["en-es-it-pt"]);
        assert_eq!(ids(&["sv", "en", "da"]), ["nl-sv-no-da-is-af", "en-ru-uk"]);
        assert_eq!(ids(&["en", "ru", "it"]), ["en-ru-uk", "en-es-it-pt"]);
        assert!(ids(&["mt", "xx"]).is_empty() && can_hear("mt") && !can_hear("xx") && can_hear("no"));
        // Only the large file hears Maltese: it is listed as such, and brings what finds the voice.
        assert!(packs_for(&["mt".into()], false, Path::new("nowhere")).iter().map(|p| (p.id.as_str(), p.what, p.bytes)).eq([("parakeet-ultra", What::HearsExactly, 486_280_096 + 18_044_508 + 1_936_861)]));
        for l in LANGUAGES { assert!(can_hear(l), "{l}"); }
        // Nobody else gets the large file.
        let ids = |l: &[&str]| rows(&l.iter().map(|l| l.to_string()).collect::<Vec<_>>(), true).iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(&["sv", "en", "mt"]), ["nl-sv-no-da-is-af", "en-ru-uk", "parakeet-ultra", "supertonic-3"]);
        for l in LANGUAGES.iter().filter(|l| **l != "mt") { assert!(!ids(&[l]).contains(&"parakeet-ultra"), "{l}"); }
        assert!(memory() > 1.0);
        let p = &packs_for(&["sv".into(), "en".into()], false, Path::new("nowhere"))[0];
        assert_eq!((p.bytes, p.is_here), (38_278_216 + 1_936_861 + 3_877_996, false));
    }
    /// Some 70 MB from where the app gets them: `cargo test -p wf-voice -- --ignored --nocapture fetches`.
    #[test]
    #[ignore = "fetches files from the internet"]
    fn fetches() {
        let d = std::env::temp_dir().join(format!("wf-fetch-{}", std::process::id()));
        let of = |d: &Path| packs_for(&["en".into(), "sv".into()], false, d).swap_remove(0);
        let p = of(&d);
        // Given up halfway, it says so at once and goes on from there.
        let (stop, t) = (Stop::new(), std::time::Instant::now());
        let (mut far, mut given_up) = (0.0, None);
        let r = get(&p, &d, &mut |f| { far = f; if f > 0.6 && given_up.is_none() { stop.set(); given_up = Some(std::time::Instant::now()); } }, &stop);
        let after = given_up.unwrap().elapsed();
        println!("given up at {far:.2} after {:?}: {r:?}, {after:?} after it was told to stop", t.elapsed());
        assert!(r.is_err() && after < std::time::Duration::from_millis(500) && !of(&d).is_here);
        let (left, t, mut first) = (of(&d), std::time::Instant::now(), None);
        assert!(left.bytes < p.bytes);
        get(&left, &d, &mut |f| { first.get_or_insert(f); }, &Stop::new()).unwrap();
        println!("the rest of {} of {} bytes began at {first:?} and took {:?}", left.bytes, p.bytes, t.elapsed());
        assert!(of(&d).is_here && of(&d).bytes == 0);
        // A piece out of the middle of a zip, and some files out of a .tar.gz.
        for f in [&ORT, &ENGINE] { let t = std::time::Instant::now(); f.fetch(&d, &Stop::new(), &mut |_| ()).unwrap(); println!("{} took {:?}", f.name, t.elapsed()); assert!(f.is_here(&d)); }
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        println!("{left:?}");
        assert!(!left.iter().any(|n| n.contains(".new") || n.contains(".fetch")));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Puts one pack (WINDFALL_TRY) into the folder of packs that the other trials use (WINDFALL_PACKS).
    #[test]
    #[ignore = "fetches files from the internet"]
    fn gets() {
        let (Ok(id), Some(d)) = (std::env::var("WINDFALL_TRY"), std::env::var_os("WINDFALL_PACKS")) else { return };
        let (d, t) = (Path::new(&d), std::time::Instant::now());
        let row = ROWS.iter().find(|r| r.id == id).unwrap();
        let p = Pack { id, bytes: row.all(1).filter(|f| !f.is_here(d)).map(|f| f.bytes).sum(), ..Pack::default() };
        get(&p, d, &mut |_| (), &Stop::new()).unwrap();
        println!("{} bytes took {:?}", p.bytes, t.elapsed());
        assert!(row.all(1).all(|f| f.is_here(d)));
    }
    /// Somebody on this computer who gives this to whoever asks, as often as they ask.
    fn gives(b: Vec<u8>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/x", l.local_addr().unwrap());
        std::thread::spawn(move || for s in l.incoming().flatten() {
            let (mut r, mut line) = (BufReader::new(s), String::new());
            while r.read_line(&mut line).is_ok_and(|n| n > 2) { line.clear(); }
            let _ = write!(r.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).and_then(|()| r.get_mut().write_all(&b));
        });
        at
    }
    #[test]
    fn what_cannot_be_unpacked_leaves_nothing_behind() {
        let d = std::env::temp_dir().join(format!("wf-half-{}", std::process::id()));
        // A gzip file with one stored block, of which more comes than there should be: it breaks off in the middle of writing, as on a full disk.
        let n = 60_000u16;
        let b: Vec<u8> = [&[0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 0, 1][..], &n.to_le_bytes(), &(!n).to_le_bytes(), &vec![b'x'; n as usize], &[0; 8]].concat();
        let (bytes, sum) = (b.len() as u64, &*wf_base::hash::hex(&wf_base::hash::sha256(&b)).leak());
        let at = gives(b);
        for how in [How::Gz, How::Tar(&[("a", 5)])] {
            let f = File { name: "half.tzf", url: "", bytes, sum, full: 5, how };
            assert!(f.fetch_from(&at, &d, &Stop::new(), &mut |_| ()).is_err());
            assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "{:?}", std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_full_disk_is_told_before_anything_is_fetched() {
        let d = std::env::temp_dir().join(format!("wf-full-{}", std::process::id()));
        // More than any disk has. Nobody is asked for it, and no folder is made.
        let f = File { name: "large.tzf", url: "http://127.0.0.1:9/x", bytes: 1 << 60, sum: "", full: 1 << 60, how: How::Gz };
        let Err(Why::Full(n)) = f.fetch(&d.join("not").join("there"), &Stop::new(), &mut |_| ()) else { panic!() };
        assert!(n > 1 << 60 && !d.exists());
        assert_eq!((lacks(&d, 0), lacks(Path::new("Q:\\nowhere"), 1 << 60)), (None, None));
        // Each file once, the largest of those that come packed beside them, and of an engine in a .tar.gz what comes out of it. What has come already is not needed again.
        let engine = 13_394_944;
        assert_eq!(room_for(&[&SILERO, &TINYLID], &d), 2_204_103 + 4_443_098 + 3_877_996);
        assert_eq!(room_for(&[&ORT, &ENGINE], &d), 22_668_600 + engine + 18_044_508);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("silero_vad.onnx.fetch.part"), [0; 1000]).unwrap();
        assert_eq!(room_for(&[&SILERO], &d), 2_204_103 + 1_936_861 - 1000);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_what_nobody_needs_is_thrown_away() {
        let d = std::env::temp_dir().join(format!("wf-packs-{}", std::process::id()));
        std::fs::create_dir_all(d.join("supertonic-3")).unwrap();
        std::fs::create_dir_all(d.join("parakeet-tdt-0.6b-v3/more")).unwrap();
        for f in ["en-ru-uk.tzf", "fr-de.tzf", "fr-de.tzf.fetch.part", "tinylid.bin", "silero_vad.onnx", "supertonic-3/tts.json", "mine.txt"] { std::fs::write(d.join(f), "x").unwrap(); }
        tidy(&["en".into()], false, &d);
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["en-ru-uk.tzf", "mine.txt", "silero_vad.onnx"]);
        std::fs::remove_dir_all(d).unwrap();
    }
}
