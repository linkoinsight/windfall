//! The exact engine: transcribe.cpp 0.6.0 (MIT), for Parakeet and its children, through its C interface. Its library is fetched together with the large
//! file and never part of the program.
use crate::engine::{Engine, How, Read, Word};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::*;
use windows::core::{HSTRING, PCSTR};

type Raw = *mut c_void;
#[repr(C)] struct LoadParams { size: u64, backend: i32, device: Raw, no_mmap: bool, metadata_only: bool }
#[repr(C)] struct SessionParams { size: u64, threads: i32, kv: i32, context: i32 }
#[repr(C)] struct RunParams { size: u64, task: i32, times: i32, punctuation: i32, numbers: i32, speakers: i32, language: *const c_char, target: *const c_char, keep_tags: bool, family: *const c_void, drafts: i32, words: *const *const c_char, n_words: i32, prompt: *const c_char, prefix: *const c_char, style: i32 }
#[repr(C)] struct Token { size: u64, id: c_int, p: f32, from: i64, to: i64, segment: c_int, word: c_int, text: *const c_char }

macro_rules! functions { ($($name:ident: $symbol:literal fn($($a:ty),*) $(-> $r:ty)?;)*) => {
    /// The functions of transcribe.dll that are used here, looked up once. The library itself stays until the process ends: it has threads of its own.
    struct Api { $($name: unsafe extern "C" fn($($a),*) $(-> $r)?),* }
    impl Api { fn find(lib: HMODULE) -> Result<Api, String> { Ok(Api { $($name: {
        let f = unsafe { GetProcAddress(lib, PCSTR(concat!($symbol, "\0").as_ptr())) }.ok_or(concat!("the engine has no ", $symbol))?;
        // SAFETY: every type is as in transcribe.h 0.6.0, and the sizes of what is handed over are compared below.
        unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn($($a),*) $(-> $r)?>(f) }
    }),* }) } }
} }
functions! {
    version: "transcribe_version" fn() -> *const c_char;
    size_of: "transcribe_abi_struct_size" fn(c_int) -> usize;
    quiet: "transcribe_log_set" fn(Option<unsafe extern "C" fn(c_int, *const c_char, Raw)>, Raw);
    backends: "transcribe_init_backends" fn(*const c_char) -> c_int;
    why: "transcribe_status_string" fn(c_int) -> *const c_char;
    load_defaults: "transcribe_model_load_params_init" fn(*mut LoadParams);
    session_defaults: "transcribe_session_params_init" fn(*mut SessionParams);
    run_defaults: "transcribe_run_params_init" fn(*mut RunParams);
    token_defaults: "transcribe_token_init" fn(*mut Token);
    open: "transcribe_open" fn(*const c_char, *const LoadParams, *const SessionParams, *mut Raw) -> c_int;
    close: "transcribe_close" fn(Raw);
    model: "transcribe_get_model" fn(Raw) -> Raw;
    supports: "transcribe_model_supports" fn(Raw, c_int) -> bool;
    on_stop: "transcribe_set_abort_callback" fn(Raw, Option<unsafe extern "C" fn(Raw) -> bool>, Raw);
    run: "transcribe_run" fn(Raw, *const f32, c_int, *const RunParams) -> c_int;
    n_tokens: "transcribe_n_tokens" fn(Raw) -> c_int;
    token: "transcribe_get_token" fn(Raw, c_int, *mut Token) -> c_int;
}

pub fn of_path(p: &Path) -> HSTRING { use std::os::windows::ffi::OsStrExt; HSTRING::from_wide(&p.as_os_str().encode_wide().collect::<Vec<_>>()) }
// SAFETY: a text of the engine's own, which ends with a zero. It is copied before anything else is asked of the engine.
fn told(p: *const c_char) -> String { if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() } }
fn c(text: &str) -> Result<CString, String> { CString::new(text).map_err(|_| "a name with a zero in it".into()) }

pub struct Transcribe { api: Api, session: Raw, takes_words: bool, /** Where the engine looks between two steps. It has to live as long as the session. */ stop: Box<Watch> }
#[derive(Default)]
struct Watch(std::sync::Mutex<Option<(Arc<AtomicBool>, Option<Instant>)>>);
// SAFETY: `at` is what `open` gave along, the `Watch` in its box. That stays until the session is closed (`Drop` does it first), and is only looked into through its lock.
unsafe extern "C" fn is_stopped(at: Raw) -> bool { let w = unsafe { &*(at as *const Watch) }; w.0.lock().is_ok_and(|w| w.as_ref().is_some_and(|(gone, until)| gone.load(Ordering::Relaxed) || until.is_some_and(|u| Instant::now() > u))) }
unsafe extern "C" fn unheard(_: c_int, _: *const c_char, _: Raw) {}

impl Transcribe {
    pub fn open(tools: &Path, model: &Path, threads: i32) -> Result<Transcribe, String> {
        runtime()?;
        // SAFETY, where nothing else is said: the functions have the types of transcribe.h, the texts end with a zero, and all that is lent lives until the call is over.
        let lib = unsafe { LoadLibraryExW(&of_path(&tools.join("transcribe.dll")), None, LOAD_WITH_ALTERED_SEARCH_PATH) }.map_err(|e| format!("the speech engine does not start: {}", e.message()))?;
        let api = Api::find(lib)?;
        let version = told(unsafe { (api.version)() });
        // Their numbers in the list of what crosses over: load, session, run, token. A library with other ones would write over our memory.
        for (n, ours) in [(0, size_of::<LoadParams>()), (1, size_of::<SessionParams>()), (2, size_of::<RunParams>()), (8, size_of::<Token>())] {
            if unsafe { (api.size_of)(n) } != ours { return Err(format!("this speech engine ({version}) is not the one it was built for")); }
        }
        unsafe { (api.quiet)(Some(unheard), std::ptr::null_mut()) };
        let failed = |what: &str, r: c_int| format!("{what}: {}", told(unsafe { (api.why)(r) }));
        // Only the processor: a broken graphics driver would take the process with it.
        let folder = c(&tools.to_string_lossy())?;
        let r = unsafe { (api.backends)(folder.as_ptr()) };
        if r != 0 { return Err(failed("the speech engine finds nothing to work with", r)); }
        let path = c(&model.to_string_lossy())?;
        let mut session = std::ptr::null_mut();
        let r = unsafe {
            // SAFETY: numbers, false and pointers to nothing are all good as zeros. The engine then writes in what it wants there; that both sides mean something of the same size was looked at above.
            let (mut l, mut s): (LoadParams, SessionParams) = (std::mem::zeroed(), std::mem::zeroed());
            (api.load_defaults)(&mut l); (api.session_defaults)(&mut s);
            l.backend = 1; s.threads = threads;
            (api.open)(path.as_ptr(), &l, &s, &mut session)
        };
        if r != 0 || session.is_null() { return Err(failed("the language pack does not open", r)); }
        let stop = Box::<Watch>::default();
        unsafe { (api.on_stop)(session, Some(is_stopped), &*stop as *const Watch as Raw) };
        let takes_words = unsafe { (api.supports)((api.model)(session), 7) };
        Ok(Transcribe { api, session, takes_words, stop })
    }
}
// SAFETY: one thread opens it and another uses it, never two at a time: every use wants it for itself alone (`&mut self`).
unsafe impl Send for Transcribe {}
impl Drop for Transcribe { fn drop(&mut self) { unsafe { (self.api.close)(self.session) }; } }

/// It tells where a word begins, and the others tell when they wrote it, which is this much later (ms).
const LATER: i64 = 200;
impl Engine for Transcribe {
    fn read(&mut self, sound: &[f32], how: &How, stop: &Arc<AtomicBool>) -> Result<Read, String> {
        let n = c_int::try_from(sound.len()).map_err(|_| "too much sound at once")?;
        if n == 0 { return Ok(Read::default()); }
        let language = c(how.language)?;
        let words: Vec<CString> = if self.takes_words { how.likely.iter().filter_map(|w| c(w).ok()).collect() } else { Vec::new() };
        let words: Vec<*const c_char> = words.iter().map(|w| w.as_ptr()).collect::<Vec<_>>();
        if let Ok(mut s) = self.stop.0.lock() { *s = Some((stop.clone(), how.within.map(|w| Instant::now() + w))); }
        let r = unsafe {
            // Zeros are good for all of it, as above. What it points to, the language and the words, lives until the end of this function.
            let mut p: RunParams = std::mem::zeroed();
            (self.api.run_defaults)(&mut p);
            p.language = language.as_ptr();
            if !words.is_empty() { (p.words, p.n_words) = (words.as_ptr(), words.len() as i32); }
            (self.api.run)(self.session, sound.as_ptr(), n, &p)
        };
        if let Ok(mut s) = self.stop.0.lock() { *s = None; }
        if r != 0 { return Err(told(unsafe { (self.api.why)(r) })); }
        let mut words: Vec<Word> = Vec::new();
        let mut many = 0.0;
        for i in 0..unsafe { (self.api.n_tokens)(self.session) } {
            let (p, from, text) = unsafe { let mut t: Token = std::mem::zeroed(); (self.api.token_defaults)(&mut t); if (self.api.token)(self.session, i, &mut t) != 0 { continue; } (t.p, t.from, told(t.text)) };
            let p = if p.is_finite() { p.clamp(1e-4, 1.0) } else { 1e-4 };
            // A token that begins with a space begins a word.
            match words.last_mut().filter(|_| !text.starts_with([' ', '\u{2581}'])) {
                Some(w) => { w.text.push_str(&text); many += 1.0; w.sure = (w.sure.ln() * (many - 1.0) / many + p.ln() / many).exp(); }
                None => { many = 1.0; words.push(Word { text: text.trim_start_matches([' ', '\u{2581}']).to_string(), at: (from + LATER) as f32 / 1000.0, sure: p }); }
            }
        }
        words.retain(|w| !w.text.trim().is_empty());
        Ok(Read { words, over: None, weak: false })
    }
}

/// The engine is built with Microsoft's C++ and wants its runtime, which is not part of Windows. Nearly every computer has it from some
/// other program; where not, Windows' own apps have brought one along, and once it is loaded from there the engine finds it by its name.
pub fn runtime() -> Result<(), String> {
    const FILES: [&str; 4] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "msvcp140_1.dll"];
    if FILES.iter().all(|f| unsafe { LoadLibraryExW(&HSTRING::from(*f), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok()) { return Ok(()); }
    for folder in brought_along() { if FILES.iter().all(|f| unsafe { LoadLibraryExW(&of_path(&folder.join(f)), None, LOAD_WITH_ALTERED_SEARCH_PATH) }.is_ok()) { return Ok(()); } }
    Err("Microsoft's C++ runtime is not on this computer".into())
}
/// Where the packages of Microsoft's C++ runtime lie, the newest last.
fn brought_along() -> Vec<std::path::PathBuf> {
    use windows::Win32::Storage::Packaging::Appx::*;
    use windows::core::{PWSTR, w};
    let family = w!("Microsoft.VCLibs.140.00.UWPDesktop_8wekyb3d8bbwe");
    let (mut n, mut letters) = (0u32, 0u32);
    let _ = unsafe { GetPackagesByPackageFamily(family, &mut n, None, &mut letters, None) };
    if n == 0 || letters == 0 { return Vec::new(); }
    let (mut names, mut text) = (vec![PWSTR::null(); n as usize], vec![0u16; letters as usize]);
    if unsafe { GetPackagesByPackageFamily(family, &mut n, Some(names.as_mut_ptr()), &mut letters, Some(PWSTR(text.as_mut_ptr()))) }.is_err() { return Vec::new(); }
    text.split(|&c| c == 0).filter(|name| !name.is_empty()).map(wf_base::text::from_wide).filter(|name| name.contains("_x64_")).filter_map(|name| {
        let name = HSTRING::from(name);
        let mut long = 0u32;
        let _ = unsafe { GetPackagePathByFullName(&name, &mut long, None) };
        let mut path = vec![0u16; long as usize];
        unsafe { GetPackagePathByFullName(&name, &mut long, Some(PWSTR(path.as_mut_ptr()))) }.ok().ok()?;
        Some(std::path::PathBuf::from(wf_base::text::from_wide(&path)))
    }).collect()
}
