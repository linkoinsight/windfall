//! Packs `texts/<area>.<language>.json` and the lists of `said/` into one compressed piece. What is wrong in them stops the build here.
#[path = "../wf-base/src/json.rs"]
#[allow(dead_code)]
mod json;
#[path = "src/pack.rs"]
#[allow(dead_code)]
mod pack;
use json::Json;
use pack::{FORM, FORMS, ITEM, KINDS, LANGUAGES, PART};
use std::collections::BTreeMap;
use std::path::Path;

fn read(path: &Path) -> Json {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Json::parse(text.trim_start_matches('\u{feff}')).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()))
}

/// A text, or one for each form of the number: `{"1": …, "one": …, "other": …}`.
fn text(j: &Json, at: &str) -> String {
    if let Some(t) = j.str() { return t.to_string(); }
    let forms = j.entries();
    assert!(!forms.is_empty(), "{at}: neither a text nor forms of a number");
    forms.iter().map(|(form, t)| {
        let sign = FORMS.iter().position(|f| f == form).map(|i| (b'a' + i as u8) as char).or_else(|| form.parse::<u8>().ok().filter(|n| *n < 10).map(|n| (b'0' + n) as char));
        format!("{FORM}{}{}", sign.unwrap_or_else(|| panic!("{at}: no form of a number is called {form:?}")), t.str().unwrap_or_else(|| panic!("{at}: {form} is no text")))
    }).collect()
}

fn main() {
    println!("cargo::rerun-if-changed=texts");
    println!("cargo::rerun-if-changed=said");
    println!("cargo::rerun-if-changed=src/pack.rs");
    println!("cargo::rerun-if-changed=../wf-base/src/json.rs");
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut files: Vec<_> = std::fs::read_dir("texts").expect("the folder texts").flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    for path in files {
        let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        let language = name.rsplit('.').next().unwrap_or_default();
        let l = LANGUAGES.iter().position(|(code, ..)| *code == language).unwrap_or_else(|| panic!("{}: no language is called {language:?}", path.display()));
        for (key, t) in read(&path).entries() {
            let t = text(t, &format!("{name} {key}"));
            assert!(!t.contains([ITEM, PART]), "{name} {key}: a sign that divides the pack");
            let place = &mut all.entry(key.clone()).or_insert_with(|| vec![String::new(); LANGUAGES.len()])[l];
            assert!(place.is_empty(), "{name}: {key} is in another area too");
            *place = t;
        }
    }
    for (key, texts) in &all { assert!(!texts[0].is_empty(), "{key} has no English"); }

    let list = |words: Vec<String>| words.join(&ITEM.to_string());
    let mut parts = vec![list(all.keys().cloned().collect())];
    for l in 0..LANGUAGES.len() { parts.push(list(all.values().map(|t| t[l].clone()).collect())); }
    let said = read(Path::new("said/said.json"));
    for (language, ..) in LANGUAGES {
        let lists = said.get(language);
        assert!(lists.entries().iter().all(|(k, _)| KINDS.contains(&k.as_str())), "said.json: {language} has a list nobody knows");
        parts.push(list(KINDS.iter().map(|k| lists.get(k).list().iter().map(|p| p.text().to_string()).collect::<Vec<_>>().join(&FORM.to_string())).collect()));
    }
    let raw = parts.join(&PART.to_string());
    let packed = shrink(raw.as_bytes());
    println!("cargo::rustc-env=WF_WORDS_BYTES={}", raw.len());
    std::fs::write(Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("words.bin"), packed).expect("words.bin");
}

/// Windows' own compression (cabinet.dll), as it is taken apart again in the program. In one block, it is 129 KB of 419; in the blocks of 64 KB
/// it takes by itself 139, MSZIP makes it 135 and XPRESS with Huffman 184.
fn shrink(raw: &[u8]) -> Vec<u8> {
    use std::ffi::c_void;
    #[link(name = "cabinet", kind = "raw-dylib")]
    unsafe extern "system" {
        fn CreateCompressor(algorithm: u32, allocation: *const c_void, handle: *mut *mut c_void) -> i32;
        fn SetCompressorInformation(handle: *mut c_void, class: u32, value: *const c_void, size: usize) -> i32;
        fn Compress(handle: *mut c_void, from: *const u8, size: usize, to: *mut u8, room: usize, done: *mut usize) -> i32;
        fn CloseCompressor(handle: *mut c_void) -> i32;
    }
    let mut h = std::ptr::null_mut();
    let mut out = vec![0u8; raw.len() + 4096];
    let mut size = 0;
    let block = 1u32 << 20;
    // SAFETY: the handle and the room are ours, and their sizes are told as they are.
    let went_well = unsafe {
        CreateCompressor(pack::WAY, std::ptr::null(), &mut h) != 0 && {
            const BLOCK_SIZE: u32 = 1;
            SetCompressorInformation(h, BLOCK_SIZE, (&raw const block).cast(), 4);
            let ok = Compress(h, raw.as_ptr(), raw.len(), out.as_mut_ptr(), out.len(), &mut size) != 0;
            CloseCompressor(h);
            ok
        }
    };
    assert!(went_well, "Windows could not compress the texts");
    out.truncate(size);
    out
}
