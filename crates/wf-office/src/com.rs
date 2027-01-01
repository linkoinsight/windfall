//! The wire to other programs: one call and its arguments, values both ways, and what a program answers when it says no.
use crate::busy;
use crate::thing::{Origin, Thing};
use crate::Any;
use std::mem::{ManuallyDrop, take};
use wf_base::time;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Variant::*;
use windows::core::{AgileReference, BSTR, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR};

/// English, whatever language Office is in: names of functions and numbers in formulas are then the ones everybody writes.
pub const LANGUAGE: u32 = 0x409;
const NO_IID: GUID = GUID::zeroed();

/// Why a program did not do it.
#[derive(Debug, Clone)]
pub struct No { pub code: HRESULT, /** In its own words. */ pub words: String, /** Which argument it was about, counted from the first. */ pub arg: Option<usize> }
pub type Is<T> = Result<T, No>;
impl No {
    pub fn new(code: HRESULT, words: impl Into<String>) -> No { No { code, words: words.into(), arg: None } }
    pub fn is(&self, code: HRESULT) -> bool { self.code == code }
}
impl From<windows::core::Error> for No { fn from(e: windows::core::Error) -> No { No::new(e.code(), e.message().trim()) } }

/// COM is on for this thread from the first use to its end. The way Office wants it, unless somebody has chosen another way here already.
pub fn ready() {
    thread_local! { static ON: () = { let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }; } }
    ON.with(|_| {});
}

/// The number of a name, asked of the object itself. More names than one: the first is the member, the others its arguments.
pub fn number_of(d: &IDispatch, names: &[&str]) -> Is<Vec<i32>> {
    let wide: Vec<HSTRING> = names.iter().map(|n| HSTRING::from(*n)).collect();
    let all: Vec<PCWSTR> = wide.iter().map(|w| PCWSTR(w.as_ptr())).collect();
    let mut ids = vec![DISPID_UNKNOWN; names.len()];
    busy::patient(|| unsafe { d.GetIDsOfNames(&NO_IID, all.as_ptr(), all.len() as u32, LANGUAGE, ids.as_mut_ptr()) })?;
    Ok(ids)
}

/// `args` as they are written; `named` are the numbers of the last ones, in the same order.
pub fn invoke(d: &IDispatch, id: i32, how: DISPATCH_FLAGS, mut args: Vec<VARIANT>, named: &[i32]) -> Is<VARIANT> {
    args.reverse();
    let mut names: Vec<i32> = named.iter().rev().copied().collect();
    let count = args.len();
    let p = DISPPARAMS { rgvarg: args.as_mut_ptr(), rgdispidNamedArgs: names.as_mut_ptr(), cArgs: count as u32, cNamedArgs: names.len() as u32 };
    let (mut out, mut why, mut at) = (VARIANT::default(), EXCEPINFO::default(), u32::MAX);
    let done = busy::patient(|| {
        out = VARIANT::default();
        let r = unsafe { d.Invoke(id, &NO_IID, LANGUAGE, how, &p, Some(&mut out), Some(&mut why), Some(&mut at)) };
        // Some programs say that they are busy in the words of the error and not in its number.
        match r { Err(e) if e.code() == DISP_E_EXCEPTION && busy::is_busy(HRESULT(why.scode)) => { said(&mut why); Err(HRESULT(why.scode).into()) } r => r }
    });
    let e = match done { Ok(()) => return Ok(out), Err(e) => e };
    let code = if e.is(DISP_E_EXCEPTION) && why.scode != 0 { HRESULT(why.scode) } else { e.code };
    let words = said(&mut why);
    let words = if words.is_empty() { if code == e.code { e.words.clone() } else { code.message().trim().to_string() } } else { words };
    let arg = (e.is(DISP_E_TYPEMISMATCH) || e.is(DISP_E_PARAMNOTFOUND)).then_some((at as usize) < count).filter(|y| *y).map(|_| count - 1 - at as usize);
    Err(No { code, words, arg })
}

/// What it says itself, taken out so that nothing of it is left behind.
fn said(e: &mut EXCEPINFO) -> String {
    if let Some(fill) = e.pfnDeferredFillIn.take() { let _ = unsafe { fill(e) }; }
    let (words, _source, _help) = (take(&mut *e.bstrDescription), take(&mut *e.bstrSource), take(&mut *e.bstrHelpFile));
    wf_base::text::one_line(&text(&words), 400)
}

/// What another program says is text, and may be half of a letter.
pub fn text(b: &BSTR) -> String { String::from_utf16_lossy(b) }

// ---- values

/// Left out: the program takes its own.
pub fn left_out() -> VARIANT { tagged(VT_ERROR, VARIANT_0_0_0 { scode: DISP_E_PARAMNOTFOUND.0 }) }
fn tagged(vt: VARENUM, value: VARIANT_0_0_0) -> VARIANT { VARIANT { Anonymous: VARIANT_0 { Anonymous: ManuallyDrop::new(VARIANT_0_0 { vt, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: value }) } } }

/// The clock on the wall as programs count it: days since the end of 1899. Before that day the part after the comma still counts forwards.
pub fn date_from(d: f64) -> f64 {
    let days = if d < 0.0 { d.trunc() + d.trunc() - d } else { d };
    let wall = (days * time::DAY).round() + time::from_utc(1899.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0);
    time::utc(wall).map_or(f64::NAN, |c| time::from_local(c.year as f64, c.month as f64, c.day as f64, c.hour as f64, c.minute as f64, c.second as f64, c.milli as f64))
}
pub fn date_to(ms: f64) -> f64 {
    let Some(c) = time::local(ms) else { return 0.0 };
    let wall = time::from_utc(c.year as f64, c.month as f64, c.day as f64, c.hour as f64, c.minute as f64, c.second as f64, c.milli as f64);
    let d = (wall - time::from_utc(1899.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0)) / time::DAY;
    if d < 0.0 && d.fract() != 0.0 { d.floor() + d.floor() - d } else { d }
}

pub fn to(v: &Any) -> VARIANT {
    match v {
        Any::Nothing => VARIANT::default(), Any::Bool(b) => (*b).into(), Any::Text(s) => s.as_str().into(),
        Any::Num(n) if n.fract() == 0.0 && n.abs() < 2_147_483_648.0 => (*n as i32).into(), Any::Num(n) => (*n).into(),
        Any::Date(ms) => tagged(VT_DATE, VARIANT_0_0_0 { date: date_to(*ms) }),
        Any::Thing(t) => t.raw().map_or_else(VARIANT::default, |d| d.clone().into()),
        Any::Table(rows) => table(rows),
    }
}

/// A list counts from 0, as the ones a macro makes do; a table from 1, as a range gives them.
fn table(rows: &[Vec<Any>]) -> VARIANT {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    let (high, flat) = (rows.len(), rows.len() <= 1);
    let bounds = if flat { [SAFEARRAYBOUND { cElements: wide as u32, lLbound: 0 }; 2] } else { [SAFEARRAYBOUND { cElements: high as u32, lLbound: 1 }, SAFEARRAYBOUND { cElements: wide as u32, lLbound: 1 }] };
    let sa = unsafe { SafeArrayCreate(VT_VARIANT, if flat { 1 } else { 2 }, bounds.as_ptr()) };
    if sa.is_null() { return VARIANT::default(); }
    if let Some(l) = Locked::new(sa) {
        let base = l.data as *mut VARIANT;
        // Down the columns first: so are they laid.
        for (r, row) in rows.iter().enumerate() { for (c, v) in row.iter().enumerate() { unsafe { base.add(if flat { c } else { c * high + r }).write(to(v)) } } }
    }
    tagged(VARENUM(VT_ARRAY.0 | VT_VARIANT.0), VARIANT_0_0_0 { parray: sa })
}

struct Locked { sa: *const SAFEARRAY, data: *mut u8 }
impl Locked { fn new(sa: *const SAFEARRAY) -> Option<Locked> { let mut p = std::ptr::null_mut(); unsafe { SafeArrayAccessData(sa, &mut p) }.ok()?; Some(Locked { sa, data: p as *mut u8 }) } }
impl Drop for Locked { fn drop(&mut self) { let _ = unsafe { SafeArrayUnaccessData(self.sa) }; } }

/// Most cells taken in one go. A whole sheet is seventeen thousand million of them.
const MOST_CELLS: usize = 20_000_000;

pub fn from(v: &VARIANT, of: &Origin) -> Is<Any> {
    let vt = v.vt();
    // SAFETY: each field is read only under the kind that says it is that one.
    let x = unsafe { &v.Anonymous.Anonymous.Anonymous };
    unsafe {
        if vt.0 & VT_BYREF.0 != 0 { let mut own = VARIANT::default(); VariantCopyInd(&mut own, v)?; return if own.vt().0 & VT_BYREF.0 != 0 { Ok(Any::Nothing) } else { from(&own, of) }; }
        if vt.0 & VT_ARRAY.0 != 0 { return cells(x.parray, VARENUM(vt.0 & VT_TYPEMASK.0), of).map(Any::Table); }
        Ok(match vt {
            VT_BOOL => Any::Bool(x.boolVal.as_bool()), VT_BSTR => Any::Text(text(&x.bstrVal)), VT_DATE => Any::Date(date_from(x.date)),
            VT_I1 => Any::Num(x.cVal as f64), VT_UI1 => Any::Num(x.bVal as f64), VT_I2 => Any::Num(x.iVal as f64), VT_UI2 => Any::Num(x.uiVal as f64), VT_I4 | VT_INT => Any::Num(x.lVal as f64), VT_UI4 | VT_UINT => Any::Num(x.ulVal as f64),
            VT_I8 => Any::Num(x.llVal as f64), VT_UI8 => Any::Num(x.ullVal as f64), VT_R8 => Any::Num(x.dblVal),
            // 0.7 in half the room is 0.699999988: the shortest number that is the same one there is what was meant.
            VT_R4 => Any::Num(x.fltVal.to_string().parse().unwrap_or(x.fltVal as f64)),
            VT_CY => Any::Num(x.cyVal.int64 as f64 / 10_000.0), VT_DECIMAL => Any::Num(VarR8FromDec(&v.Anonymous.decVal)?),
            VT_DISPATCH => (*x.pdispVal).as_ref().map_or(Any::Nothing, |d| Any::Thing(Thing::new(d.clone(), of))),
            VT_UNKNOWN => (*x.punkVal).as_ref().and_then(|u| busy::patient(|| u.cast::<IDispatch>()).ok()).map_or(Any::Nothing, |d| Any::Thing(Thing::new(d, of))),
            VT_ERROR => cell_error(x.scode).map_or(Any::Nothing, |e| Any::Text(e.into())),
            _ => Any::Nothing,
        })
    }
}

/// What stands in a cell that could not be worked out.
fn cell_error(code: i32) -> Option<&'static str> {
    if code as u32 >> 16 != 0x800A { return None; }
    Some(match code & 0xFFFF { 2000 => "#NULL!", 2007 => "#DIV/0!", 2015 => "#VALUE!", 2023 => "#REF!", 2029 => "#NAME?", 2036 => "#NUM!", 2042 => "#N/A", 2043 => "#GETTING_DATA", 2045 => "#SPILL!", 2046 => "#CONNECT!", 2047 => "#BLOCKED!", 2048 => "#UNKNOWN!", 2049 => "#FIELD!", 2050 => "#CALC!", _ => return None })
}

unsafe fn cells(sa: *const SAFEARRAY, vt: VARENUM, of: &Origin) -> Is<Vec<Vec<Any>>> {
    if sa.is_null() { return Ok(Vec::new()); }
    let (dims, size) = unsafe { (SafeArrayGetDim(sa), SafeArrayGetElemsize(sa) as usize) };
    let count = |d: u32| -> Is<usize> { unsafe { Ok((SafeArrayGetUBound(sa, d)? as i64 - SafeArrayGetLBound(sa, d)? as i64 + 1).max(0) as usize) } };
    let (high, wide) = match dims { 1 => (1, count(1)?), 2 => (count(1)?, count(2)?), n => return Err(No::new(DISP_E_BADINDEX, format!("a table with {n} dimensions"))) };
    if high.saturating_mul(wide) > MOST_CELLS { return Err(No::new(E_OUTOFMEMORY, format!("{high} rows of {wide} cells are too many at once"))); }
    let l = Locked::new(sa).ok_or_else(|| No::new(E_UNEXPECTED, "the table is locked"))?;
    let mut rows = Vec::with_capacity(high);
    for r in 0..high {
        let mut row = Vec::with_capacity(wide);
        for c in 0..wide {
            // SAFETY: inside of what the array says it holds, and it is locked for as long as `l` lives.
            let at = unsafe { l.data.add((c * high + r) * size) };
            row.push(if vt == VT_VARIANT { from(unsafe { &*(at as *const VARIANT) }, of)? } else { { let v = unsafe { borrowed(at, size, vt) }; from(&v, of)? } });
        }
        rows.push(row);
    }
    Ok(rows)
}

/// A cell of an array of one kind, looked at as a value and never let go of: it is still the array's.
unsafe fn borrowed(at: *const u8, size: usize, vt: VARENUM) -> ManuallyDrop<VARIANT> {
    let mut v = ManuallyDrop::new(VARIANT::default());
    unsafe {
        let to = if vt == VT_DECIMAL { &raw mut v.Anonymous as *mut u8 } else { &raw mut (*v.Anonymous.Anonymous).Anonymous as *mut u8 };
        std::ptr::copy_nonoverlapping(at, to, size.min(if vt == VT_DECIMAL { 16 } else { 8 }));
        (*v.Anonymous.Anonymous).vt = vt;
    }
    v
}

// ---- things handed from one thread to another

/// On its way to another thread. Whoever does not take it out leaves nothing behind.
pub struct Handed(Option<IStream>);
unsafe impl Send for Handed {}
impl Handed {
    pub fn new(u: &IUnknown) -> Option<Handed> { unsafe { Marshal::CoMarshalInterThreadInterfaceInStream(&IUnknown::IID, u) }.ok().map(|s| Handed(Some(s))) }
    pub fn take<T: Interface>(mut self) -> windows::core::Result<T> {
        let s = self.0.take().ok_or_else(|| windows::core::Error::from(E_UNEXPECTED))?;
        // The stream is let go of by the call itself.
        let u: IUnknown = unsafe { StructuredStorage::CoGetInterfaceAndReleaseStream(&*ManuallyDrop::new(s)) }?;
        busy::patient(|| u.cast()).map_err(|n| n.code.into())
    }
}
/// A way to a thing from any thread, as often as it is wanted. Made while its program answers: one that is busy can give none.
pub struct Reach(AgileReference<IDispatch>);
impl Reach {
    pub fn to(t: &Thing) -> Option<Reach> { AgileReference::new(t.raw()?).ok().map(Reach) }
    /// Without the number of its process.
    pub fn take(&self) -> Is<Thing> { Ok(Thing::new(self.0.resolve()?, &Origin::default())) }
}
impl Drop for Handed { fn drop(&mut self) { if let Some(s) = self.0.take() { let _ = unsafe { s.Seek(0, STREAM_SEEK_SET, None) }; let _ = unsafe { Marshal::CoReleaseMarshalData(&s) }; } } }

#[cfg(test)]
mod tests {
    use super::*;
    fn back(v: &Any) -> Any { from(&to(v), &Origin::default()).unwrap() }
    #[test]
    fn values_there_and_back() {
        for v in [Any::Bool(true), Any::Num(5.0), Any::Num(-2.5), Any::Num(3e9), Any::Text("åäö 😀".into()), Any::Text(String::new()), Any::Nothing] { assert_eq!(format!("{:?}", back(&v)), format!("{v:?}")); }
        let rows = Any::Table(vec![vec![Any::Num(1.0), Any::Text("a".into()), Any::Nothing], vec![Any::Num(2.0), Any::Bool(false), Any::Text("b".into())]]);
        assert_eq!(format!("{:?}", back(&rows)), format!("{rows:?}"));
        let list = Any::Table(vec![vec![Any::Num(1.0), Any::Num(2.0)]]);
        assert_eq!(format!("{:?}", back(&list)), format!("{list:?}"));
        // Rows of different length are filled up.
        assert!(matches!(back(&Any::Table(vec![vec![Any::Num(1.0)], vec![Any::Num(1.0), Any::Num(2.0)]])), Any::Table(t) if t[0].len() == 2 && matches!(t[0][1], Any::Nothing)));
        assert!(matches!(back(&Any::Table(vec![])), Any::Table(t) if t.iter().all(Vec::is_empty)));
    }
    #[test]
    fn dates_are_those_on_the_wall() {
        let at = |y: f64, m: f64, d: f64, h: f64| time::from_local(y, m, d, h, 30.0, 0.0, 0.0);
        assert_eq!(date_to(time::from_local(2026.0, 12.0, 30.0, 0.0, 0.0, 0.0, 0.0)), 46386.0);
        assert_eq!(date_from(46386.75), time::from_local(2026.0, 12.0, 30.0, 18.0, 0.0, 0.0, 0.0));
        for ms in [at(2026.0, 7.0, 1.0, 13.0), at(1950.0, 1.0, 1.0, 0.0), at(1895.0, 3.0, 4.0, 5.0), at(1899.0, 12.0, 29.0, 6.0)] { assert_eq!(date_from(date_to(ms)), ms); }
    }
    #[test]
    fn kinds_a_script_never_makes() {
        assert!(matches!(from(&left_out(), &Origin::default()).unwrap(), Any::Nothing));
        assert!(matches!(from(&tagged(VT_ERROR, VARIANT_0_0_0 { scode: 0x800A_07FAu32 as i32 }), &Origin::default()).unwrap(), Any::Text(t) if t == "#N/A"));
        assert!(matches!(from(&tagged(VT_R4, VARIANT_0_0_0 { fltVal: 0.7 }), &Origin::default()).unwrap(), Any::Num(n) if n == 0.7));
        assert!(matches!(from(&tagged(VT_CY, VARIANT_0_0_0 { cyVal: CY { int64: 12_3400 } }), &Origin::default()).unwrap(), Any::Num(n) if n == 12.34));
        let bytes = unsafe { let b = SAFEARRAYBOUND { cElements: 3, lLbound: 0 }; let sa = SafeArrayCreate(VT_UI1, 1, &b); let l = Locked::new(sa).unwrap(); for i in 0..3 { *l.data.add(i) = i as u8 + 7; } drop(l); tagged(VARENUM(VT_ARRAY.0 | VT_UI1.0), VARIANT_0_0_0 { parray: sa }) };
        assert_eq!(format!("{:?}", from(&bytes, &Origin::default()).unwrap()), "Table([[Num(7.0), Num(8.0), Num(9.0)]])");
    }
}
