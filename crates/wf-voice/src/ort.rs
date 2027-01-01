//! ONNX Runtime (MIT) by its C interface: as little of it as the voice needs. The library is fetched together with the voice and is no part of the program.
use crate::exact::{of_path, runtime};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::Arc;
use windows::Win32::System::LibraryLoader::*;
use windows::core::s;

type Raw = *mut c_void;
pub struct Ort { api: *const Raw, env: Raw, memory: Raw }
// SAFETY: the table is only read, and none of the rest is for one thread only: their own documentation allows running a session from several.
unsafe impl Send for Ort {}
unsafe impl Sync for Ort {}
#[repr(C)] struct Base { api: unsafe extern "C" fn(u32) -> *const Raw, version: unsafe extern "C" fn() -> *const c_char }

/// What an API of this number has is there in every later library, and at the same place: that is their rule. Everything used here is older.
const API: u32 = 17;
/// Places in `OrtApi`, counted in onnxruntime_c_api.h 1.32.0.
mod at {
    pub const WHY: usize = 2; pub const ENV: usize = 3; pub const TELL_NOBODY: usize = 6; pub const SESSION: usize = 7; pub const RUN: usize = 9; pub const OPTIONS: usize = 10;
    pub const THREADS: usize = 24; pub const INPUTS: usize = 30; pub const INPUT: usize = 36; pub const OUTPUT: usize = 37; pub const TENSOR: usize = 49; pub const DATA: usize = 51;
    pub const KIND: usize = 60; pub const COUNT: usize = 64; pub const SHAPE: usize = 65; pub const MEMORY: usize = 69; pub const FREE: usize = 76; pub const ALLOCATOR: usize = 78;
    pub const DROP_ENV: usize = 92; pub const DROP_STATUS: usize = 93; pub const DROP_MEMORY: usize = 94; pub const DROP_SESSION: usize = 95; pub const DROP_VALUE: usize = 96; pub const DROP_SHAPE: usize = 99; pub const DROP_OPTIONS: usize = 100;
    pub const CONFIG: usize = 130;
}
// What onnxruntime_c_api.h calls the numbers that are given to them.
const ORT_LOGGING_LEVEL_ERROR: c_int = 3;
#[allow(non_upper_case_globals)] const OrtDeviceAllocator: c_int = 0;
#[allow(non_upper_case_globals)] const OrtMemTypeDefault: c_int = 0;
const ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT: c_int = 1;
const ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64: c_int = 7;
/// Calls one of them. The types are written where it is called, as they stand in the header.
// SAFETY: the table that the library gave has a function at each of these places (it only ever grows at its end), of the types that are written beside its name. What a call is lent
// lives in the block it is called from, and longer than the call. What it makes is let go of once, by a `Held` or by the `Drop` of what holds it.
macro_rules! call { ($ort:expr, $at:ident ( $($t:ty),* ) ( $($v:expr),* )) => { unsafe { std::mem::transmute::<Raw, unsafe extern "C" fn($($t),*) -> Raw>(*$ort.api.add(at::$at))($($v),*) } } }

impl Ort {
    pub fn load(file: &Path) -> Result<Arc<Ort>, String> {
        runtime()?;
        // SAFETY, of what follows: this is the file whose sum was compared when it was fetched (packs.rs), and it is never let go of. OrtGetApiBase and the two functions of what it
        // gives have these types in the header, and Windows only knows the address of the first.
        let lib = unsafe { LoadLibraryExW(&of_path(file), None, LOAD_WITH_ALTERED_SEARCH_PATH) }.map_err(|e| format!("the engine of the voice does not start: {}", e.message()))?;
        let f = unsafe { GetProcAddress(lib, s!("OrtGetApiBase")) }.ok_or("this is no ONNX Runtime")?;
        let base = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn() -> *const Base>(f)() };
        let api = if base.is_null() { std::ptr::null() } else { unsafe { ((*base).api)(API) } };
        if api.is_null() { return Err("this ONNX Runtime is too old".into()); }
        let mut ort = Ort { api, env: std::ptr::null_mut(), memory: std::ptr::null_mut() };
        let (mut env, mut memory) = (std::ptr::null_mut(), std::ptr::null_mut());
        ort.ok(call!(ort, ENV(c_int, *const c_char, *mut Raw)(ORT_LOGGING_LEVEL_ERROR, c"voice".as_ptr(), &mut env)))?;
        ort.env = env;
        ort.ok(call!(ort, TELL_NOBODY(Raw)(ort.env)))?;
        ort.ok(call!(ort, MEMORY(c_int, c_int, *mut Raw)(OrtDeviceAllocator, OrtMemTypeDefault, &mut memory)))?;
        ort.memory = memory;
        Ok(Arc::new(ort))
    }
    /// Every function gives nothing, or what went wrong.
    fn ok(&self, status: Raw) -> Result<(), String> {
        if status.is_null() { return Ok(()); }
        let why = call!(self, WHY(Raw)(status)) as *const c_char;
        // SAFETY: a text that ends with a zero and belongs to `status`: it is copied before that is let go of.
        let why = if why.is_null() { String::new() } else { unsafe { CStr::from_ptr(why) }.to_string_lossy().chars().take(300).collect() };
        self.free(status, at::DROP_STATUS);
        Err(why)
    }
    // SAFETY: called with something the library has made, once, and with the place of the function that lets go of that kind. All of those take the one thing and give nothing.
    fn free(&self, it: Raw, at: usize) { if !it.is_null() { unsafe { std::mem::transmute::<Raw, unsafe extern "C" fn(Raw)>(*self.api.add(at))(it) }; } }
}
impl Drop for Ort { fn drop(&mut self) { self.free(self.memory, at::DROP_MEMORY); self.free(self.env, at::DROP_ENV); } }

/// Let go of at the end of the block, whatever happens before.
struct Held<'a>(&'a Ort, Raw, usize);
impl Drop for Held<'_> { fn drop(&mut self) { self.0.free(self.1, self.2); } }

#[derive(Clone, Copy)]
pub enum In<'a> { F(&'a [f32], &'a [i64]), I(&'a [i64], &'a [i64]) }
pub struct Model { ort: Arc<Ort>, session: Raw, inputs: Vec<CString>, output: CString }
// SAFETY: a session is bound to no thread.
unsafe impl Send for Model {}
impl Drop for Model { fn drop(&mut self) { self.ort.free(self.session, at::DROP_SESSION); } }
impl Model {
    pub fn open(ort: &Arc<Ort>, file: &Path, threads: usize) -> Result<Model, String> {
        let mut o = Held(ort, std::ptr::null_mut(), at::DROP_OPTIONS);
        ort.ok(call!(ort, OPTIONS(*mut Raw)(&mut o.1)))?;
        ort.ok(call!(ort, THREADS(Raw, c_int)(o.1, threads as c_int)))?;
        // Threads that have nothing to do would else go round and round for a while: somebody is working at this computer.
        ort.ok(call!(ort, CONFIG(Raw, *const c_char, *const c_char)(o.1, c"session.intra_op.allow_spinning".as_ptr(), c"0".as_ptr())))?;
        let mut m = Model { ort: ort.clone(), session: std::ptr::null_mut(), inputs: Vec::new(), output: CString::default() };
        let path = of_path(file);
        ort.ok(call!(ort, SESSION(Raw, *const u16, Raw, *mut Raw)(ort.env, path.as_ptr(), o.1, &mut m.session)))?;
        let mut a: Raw = std::ptr::null_mut();
        ort.ok(call!(ort, ALLOCATOR(*mut Raw)(&mut a)))?;
        let mut n = 0usize;
        ort.ok(call!(ort, INPUTS(Raw, *mut usize)(m.session, &mut n)))?;
        for i in 0..n { let mut p: *mut c_char = std::ptr::null_mut(); ort.ok(call!(ort, INPUT(Raw, usize, Raw, *mut *mut c_char)(m.session, i, a, &mut p)))?; m.inputs.push(m.name(p, a)?); }
        let mut p: *mut c_char = std::ptr::null_mut();
        ort.ok(call!(ort, OUTPUT(Raw, usize, Raw, *mut *mut c_char)(m.session, 0, a, &mut p)))?;
        m.output = m.name(p, a)?;
        Ok(m)
    }
    fn name(&self, p: *mut c_char, allocator: Raw) -> Result<CString, String> {
        if p.is_null() { return Err("a name is missing in the model".into()); }
        // SAFETY: a text that ends with a zero, and is ours to give back, which is the next thing.
        let name = unsafe { CStr::from_ptr(p) }.to_owned();
        self.ort.ok(call!(self.ort, FREE(Raw, Raw)(allocator, p.cast())))?;
        Ok(name)
    }
    /// What it makes of these, given in the order in which the model has them.
    pub fn run(&self, inputs: &[In]) -> Result<Vec<f32>, String> {
        let ort = &*self.ort;
        if inputs.len() != self.inputs.len() { return Err(format!("the model wants {} things and not {}", self.inputs.len(), inputs.len())); }
        let mut values = Vec::with_capacity(inputs.len());
        for i in inputs {
            let (p, bytes, n, shape, kind) = match i { In::F(x, s) => (x.as_ptr() as Raw, size_of_val(*x), x.len(), *s, ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT), In::I(x, s) => (x.as_ptr() as Raw, size_of_val(*x), x.len(), *s, ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64) };
            if shape.iter().product::<i64>() != n as i64 { return Err("the numbers do not fit their shape".into()); }
            let mut v = Held(ort, std::ptr::null_mut(), at::DROP_VALUE);
            // It only looks at them, and they live longer than it does.
            ort.ok(call!(ort, TENSOR(Raw, Raw, usize, *const i64, usize, c_int, *mut Raw)(ort.memory, p, bytes, shape.as_ptr(), shape.len(), kind, &mut v.1)))?;
            values.push(v);
        }
        let names: Vec<*const c_char> = self.inputs.iter().map(|n| n.as_ptr()).collect();
        let given: Vec<Raw> = values.iter().map(|v| v.1).collect();
        let output = self.output.as_ptr();
        let mut out = Held(ort, std::ptr::null_mut(), at::DROP_VALUE);
        ort.ok(call!(ort, RUN(Raw, Raw, *const *const c_char, *const Raw, usize, *const *const c_char, usize, *mut Raw)(self.session, std::ptr::null_mut(), names.as_ptr(), given.as_ptr(), given.len(), &output, 1, &mut out.1)))?;
        let mut shape = Held(ort, std::ptr::null_mut(), at::DROP_SHAPE);
        ort.ok(call!(ort, SHAPE(Raw, *mut Raw)(out.1, &mut shape.1)))?;
        let mut kind: c_int = 0;
        ort.ok(call!(ort, KIND(Raw, *mut c_int)(shape.1, &mut kind)))?;
        // The library itself does not look: of others there may be fewer bytes than would be read.
        if kind != ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT { return Err(format!("the model gives another kind of numbers ({kind})")); }
        let (mut n, mut p) = (0usize, std::ptr::null_mut::<f32>());
        ort.ok(call!(ort, COUNT(Raw, *mut usize)(shape.1, &mut n)))?;
        ort.ok(call!(ort, DATA(Raw, *mut *mut f32)(out.1, &mut p)))?;
        if n == 0 || p.is_null() { return Err("the model gave nothing".into()); }
        // SAFETY: the numbers belong to `out`, which `Held` keeps until the end of this function. They are f32, as was just asked, and there are as many as its shape says.
        Ok(unsafe { std::slice::from_raw_parts(p, n) }.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The smallest model there is: one step from "x" to "y", written as onnx.proto has it. `to`: the kind of numbers it makes of them.
    fn model(n: u8, to: u8) -> Vec<u8> {
        let part = |field: u8, b: &[u8]| [&[field << 3 | 2, b.len() as u8][..], b].concat();
        let num = |field: u8, v: u8| vec![field << 3, v];
        let thing = |name: &[u8], kind: u8| [part(1, name), part(2, &part(1, &[num(1, kind), part(2, &part(1, &num(1, n)))].concat()))].concat();
        let node = [part(1, b"x"), part(2, b"y"), part(4, b"Cast"), part(5, &[part(1, b"to"), num(3, to), vec![0xA0, 1, 2]].concat())].concat();
        [num(1, 8), part(7, &[part(1, &node), part(2, b"g"), part(11, &thing(b"x", 1)), part(12, &thing(b"y", to))].concat()), part(8, &num(2, 13))].concat()
    }
    /// With the library as it is fetched, in the folder that WINDFALL_PACKS names.
    #[test]
    fn only_a_model_that_gives_f32_is_believed() {
        let Some(lib) = std::env::var_os("WINDFALL_PACKS").map(|p| Path::new(&p).join(crate::packs::RUNTIME)).filter(|p| p.is_file()) else { println!("not tried: WINDFALL_PACKS names no folder with the library"); return };
        let ort = Ort::load(&lib).unwrap();
        let x: Vec<f32> = (0..100).map(|i| i as f32).collect();
        let gives = |to: u8| {
            let f = std::env::temp_dir().join(format!("wf-ort-{}-{to}.onnx", std::process::id()));
            std::fs::write(&f, model(100, to)).unwrap();
            let r = Model::open(&ort, &f, 1).and_then(|m| m.run(&[In::F(&x, &[100])]));
            std::fs::remove_file(f).unwrap();
            r
        };
        assert_eq!(gives(1), Ok(x.clone()));
        // Bytes, whole numbers, half as wide, twice as wide.
        for to in [2, 7, 10, 11] { let r = gives(to); assert!(r.as_ref().is_err_and(|e| e.ends_with(&format!("({to})"))), "{r:?}"); }
    }
}
