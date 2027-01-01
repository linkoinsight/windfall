//! Scripts that mean harm, or have no end: every one is over within its limits, and within 20 milliseconds of a stop.
//! WF_LANG_FUZZ=<minutes> lets the second test go on for so long; WF_LANG_SEED begins somewhere else; WF_LANG_MOST is
//! how many milliseconds may go by before the stop is heard.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use wf_lang::*;

#[link(name = "kernel32")]
unsafe extern "system" { fn GetCurrentThread() -> isize; fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32; }
/// What this thread has used of the processor: others who use the computer at the same time do not count.
fn cycles() -> u64 { let mut c = 0; unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c); } c }
/// How much of it a millisecond is: the most of ten tries, because others may have had the processor in between.
fn per_ms() -> f64 { (0..10).map(|_| { let (t, c) = (Instant::now(), cycles()); while t.elapsed().as_millis() < 5 { std::hint::spin_loop(); } (cycles() - c) as f64 / t.elapsed().as_secs_f64() / 1000.0 }).fold(1.0, f64::max) }

struct Watch { stop: Instant, last: Cell<u64>, stopped: Cell<Option<u64>>, longest: Cell<u64>, texts: RefCell<usize> }
impl Host for Watch {
    fn global(&self, name: &str) -> Option<Val> { matches!(name, "click" | "ask").then(|| Val::Native(name.into())) }
    fn call(&self, _: &str, args: Args, _: &Machine) -> Result<Val, Fault> { Ok(args.get(0)) }
    fn print(&self, text: String) { *self.texts.borrow_mut() += text.len(); }
    fn pulse(&self) -> Result<(), Fault> {
        let now = cycles();
        self.longest.set(self.longest.get().max(now.saturating_sub(self.last.replace(now))));
        if Instant::now() < self.stop { return Ok(()); }
        self.stopped.set(Some(self.stopped.get().unwrap_or(now)));
        Err(Fault::stop("stopped"))
    }
    fn rest(&self, _: f64) -> Result<(), Fault> { self.pulse() }
}

/// How a script went: what it ended with, and in milliseconds of the processor the longest it did not listen and how long the end took after a stop.
struct Went { how: String, deaf: f64, late: f64, whole: Duration }
fn go(source: &str, piece: usize, stop_after: Duration, limits: Limits, per_ms: f64) -> Went {
    let t = Instant::now();
    let w = Rc::new(Watch { stop: t + stop_after, last: Cell::new(cycles()), stopped: Cell::new(None), longest: Cell::new(0), texts: RefCell::new(0) });
    let mut rest = source;
    let m = Machine::new(w.clone(), limits);
    let e = m.run_while(&mut || {
        if rest.is_empty() { return Ok(None); }
        let mut n = piece.min(rest.len());
        while !rest.is_char_boundary(n) { n += 1; }
        let (now, later) = rest.split_at(n);
        rest = later;
        Ok(Some(now.into()))
    });
    let ended = cycles();
    let how = match &e.failure { Some(f) => { assert!(source.contains(f.left.trim()), "what is left is a part of the script"); f.why.clone() } None => { let _ = e.value.shown(); let _ = e.value.to_json(); "went to its end".into() } };
    let deaf = w.longest.get().max(ended.saturating_sub(w.last.get()));
    Went { how, deaf: deaf as f64 / per_ms, late: w.stopped.get().map_or(0.0, |s| ended.saturating_sub(s) as f64 / per_ms), whole: t.elapsed() }
}

fn on_a_large_stack(f: impl FnOnce() + Send + 'static) { if let Err(e) = std::thread::Builder::new().stack_size(STACK).spawn(f).unwrap().join() { std::panic::resume_unwind(e) } }

fn hostile() -> Vec<(&'static str, String)> {
    let mut all: Vec<(&'static str, String)> = [
        ("no end", "while (true) {}"),
        ("no end, and it catches everything", "for (;;) { try { while (true) {} } catch {} finally { continue } }"),
        ("a text that doubles", "let s = 'ab'; while (true) s += s"),
        ("a text that doubles inside of a list", "let s = ['ab']; while (true) s[0] = s[0] + s[0]"),
        ("a template that doubles", "let s = 'ab'; while (true) s = `${s}${s}`"),
        ("a text said very often", "let n = 0; while (true) n += 'ab'.repeat(16e6).length"),
        ("a long text gone through", "const s = 'ab'.repeat(15e6); let n = 0; while (true) { n += s.split('b').length; n += s.indexOf('c'); n += s.replaceAll('a', 'xy').length; n += s.toUpperCase().length }"),
        ("letters of a long text", "const s = 'å'.repeat(8e6); while (true) { [...s].length; s.at(-1); s.slice(-5); Array.from(s, c => c) }"),
        ("a list that doubles", "let a = [1, 2]; while (true) a = a.concat(a)"),
        ("a list that doubles by ...", "let a = [1, 2]; while (true) a = [...a, ...a]"),
        ("a list that grows while it is gone through", "let a = [1]; for (const x of a) a.push(x, {})"),
        ("a long list", "const a = Array.from({ length: 1e6 }, (_, i) => i); while (true) { a.slice().reverse(); a.map(String); [...a].sort(); a.join(); JSON.stringify(a).length; a.indexOf(-1); new Set(a).size }"),
        ("many things in a function", "function f() { const a = []; while (true) a.push({ x: 1, y: [a.length], z: 't' + a.length }) } f()"),
        ("many keys", "const m = {}; for (let i = 0; ; i++) m['k' + i] = { i }"),
        ("many things in a Map", "function f() { const m = new Map(); for (let i = 0; ; i++) m.set(i, [i]) } f()"),
        ("functions that hold each other", "for (;;) { const a = [], f = () => a; a.push(f) }"),
        ("a list in a list in a list", "let a = []; for (let i = 0; i < 1e6; i++) a = [a]; String(a); JSON.stringify([1]); a = null; 'done'"),
        ("a chain of things", "let a = null; for (;;) a = { next: a }"),
        ("a function that calls itself", "function f(n) { return f(n + 1) + 1 } while (true) { try { f(0) } catch (e) { if (!(e instanceof RangeError)) throw e } }"),
        ("calls that branch", "const f = n => n < 2 ? n : f(n - 1) + f(n - 2); f(60)"),
        ("a sort that asks for ever", "const a = Array.from({ length: 200000 }, (_, i) => i); a.sort(() => { while (true); })"),
        ("a sort without sense", "const a = Array.from({ length: 300000 }, (_, i) => i); while (true) a.sort(() => Math.random() - 0.5)"),
        ("a pattern that tries everything", "/^(a+)+$/.test('a'.repeat(40) + '!')"),
        ("a pattern that tries everything twice", "/(x+x+)+y/.test('x'.repeat(5000)); /(.*)*(.*)*z/.exec('q'.repeat(3000))"),
        ("a pattern on a long text", "const s = 'word 12 '.repeat(2e6); while (true) { s.match(/\\d+/g).length; s.replace(/(\\w+) (\\d+)/g, '$2 $1').length; s.split(/\\s/).length; /z$/.test(s) }"),
        ("a pattern that looks back", "'ab'.repeat(5000).replace(/(?<=(a|b|ab)*)c/g, ''); /(a*)*\\1b/.test('a'.repeat(3000))"),
        ("a pattern with large numbers", "/(a{0,1000}){0,1000}b/.test('a'.repeat(100000))"),
        ("a pattern made in a loop", "for (let i = 0; ; i++) new RegExp('(a|b){' + (i % 900) + ',}x{3}' + i).test('abab'.repeat(100))"),
        ("numbers with many digits", "for (;;) { (1.1).toFixed(100); (5e-324).toPrecision(100); 1e308.toString(3); (1 / 3).toString(7); Number('1' + '0'.repeat(300)) }"),
        ("numbers written for a country", "const a = Array.from({ length: 1000 }, (_, i) => i * 1.5); for (;;) a.map(n => n.toLocaleString('sv-SE', { style: 'currency', currency: 'SEK' }))"),
        ("dates", "for (let i = 0; ; i++) { const d = new Date(i * 864e5); d.toLocaleDateString('de-DE', { weekday: 'long', month: 'long', day: 'numeric' }); d.setMonth(i); String(d); d.toISOString() }"),
        ("a sort by the words of a country", "const a = Array.from({ length: 50000 }, (_, i) => 'öå' + (i * 7919 % 50021)); for (;;) a.slice().sort((x, y) => x.localeCompare(y))"),
        ("very long and padded", "for (;;) { 'x'.padStart(3e7, 'ab'); 'x'.padEnd(3e7); Array(2e6).fill(0).length; new Array(1999999).join('-') }"),
        ("more than there may be", "let a = []; a.length = 4e9"),
        ("a hole behind everything", "let a = []; a[4e9] = 1; a[1e15] = 2; a[-1] = 3; a.length"),
        ("JSON that is deep", "let s = '['.repeat(100000) + ']'.repeat(100000); try { JSON.parse(s) } catch (e) { click(e.message) } let o = {}; for (let i = 0; i < 100000; i++) o = { o }; JSON.stringify(o)"),
        ("JSON over and over", "const o = Array.from({ length: 100000 }, (_, i) => ({ i, t: 'text ' + i })); while (true) JSON.parse(JSON.stringify(o, null, 2))"),
        ("a copy that branches", "let a = [1]; for (let i = 0; i < 60; i++) a = [a, a]; while (true) { try { JSON.stringify(a) } catch (e) {} String(a); structuredClone(a); a.flat(Infinity) }"),
        ("calls with very many arguments", "const a = Array(1e6).fill(1); for (;;) { Math.max(...a); [].push(...a); String.fromCharCode(...a.slice(0, 1e5)).length }"),
        ("async that never comes", "const wait = () => new Promise(() => {}); async function f() { for (;;) { await wait(); await new Promise(r => setTimeout(r, 1e9)) } } await f()"),
        ("finally that never ends", "function f() { try { throw 1 } finally { for (;;); } } f()"),
        ("toString that calls itself", "const o = { toString() { return '' + this } }; while (true) { try { `${o}` } catch (e) {} }"),
        ("names without end", "for (let i = 0; ; i++) { const { a = 1, b: { c = 2 } = {}, ...r } = { i, d: [1, 2, 3] }; const [x, , y = 3, ...z] = r.d }"),
        ("a switch in a loop", "for (let i = 0; ; i++) switch (i % 3) { case 0: continue; case 1: { let j = i; j++ } default: i++ }"),
        ("replace that grows", "let s = 'a'; for (;;) s = s.replace(/a/g, 'aa')"),
        ("replace with a function", "const s = 'a'.repeat(1e6); for (;;) s.replace(/a/g, x => x + x)"),
        ("base64 of a long text", "const s = 'abc'.repeat(5e6); for (;;) atob(btoa(s)).length"),
        ("encoded", "const s = 'å ä'.repeat(3e6); for (;;) decodeURIComponent(encodeURIComponent(s)).length"),
        ("entries", "const o = Object.fromEntries(Array.from({ length: 300000 }, (_, i) => [i % 2 ? 'k' + i : i, i])); for (;;) { Object.entries(o).length; Object.keys(o).sort(); Object.assign({}, o); ({ ...o }) }"),
        ("normalised and compared", "const s = 'e\\u0301'.repeat(4e6); for (;;) { s.normalize('NFC') === s; s < s + 'a'; s.localeCompare(s + 'b') }"),
        ("written out", "const a = Array.from({ length: 1e6 }, (_, i) => ({ i })); for (;;) console.log(a)"),
        ("a long text made JSON and back", "const s = '\"\\\\'.repeat(7e6); while (true) JSON.parse(JSON.stringify(s)).length"),
        ("JSON that is mostly blanks", "const s = '[1,' + '\\n'.repeat(2e7) + '2]'; while (true) JSON.parse(s).length"),
        ("short patterns on a long number", "const s = '1' + '234'.repeat(3000); while (true) s.replace(/\\B(?=(\\d{3})+(?!\\d))/g, ',')"),
        ("a pattern that takes all of a long text", "const s = 'x'.repeat(3e7); while (true) { /x*y/.test(s); /(x+x+)+y/.exec(s) }"),
        ("a number out of a long text", "const s = ' '.repeat(2e7), n = '1'.repeat(2e7); while (true) { s * 1; parseInt(s); parseFloat(s + 1); isNaN(n); n < 5; parseInt(n); new Date(n); s == 0 }"),
        ("split into very many", "const s = 'a,'.repeat(2e6); for (;;) s.split(',').map(x => x.trim()).filter(Boolean).join(';')"),
        ("trimmed and searched", "const s = ' '.repeat(3e7) + 'x'; for (;;) { s.trim(); s.lastIndexOf('y'); s.includes('zz'); s.startsWith(s); s === s + '' }"),
    ].into_iter().map(|(n, s)| (n, s.to_string())).collect();
    all.push(("many signs in every call", format!("const f = n => n < 2 ? n : f(n {}1) + f(n - 2); f(60)", "- ".repeat(130))));
    all.push(("many brackets in every call", format!("const f = n => {}f(n + 1){}; f(0)", "[1, ".repeat(120), "]".repeat(120))));
    all.push(("many sums in every call", format!("const f = n => {}f(n + 1){}; while (true) try {{ f(0) }} catch {{}}", "(1 + ".repeat(120), ")".repeat(120))));
    all.push(("very deep brackets", format!("let a = {}1{}", "(".repeat(100_000), ")".repeat(100_000))));
    all.push(("very deep lists", "[".repeat(1_000_000)));
    all.push(("very deep blocks", "{".repeat(200_000)));
    all.push(("very deep ifs", "if (1) ".repeat(100_000) + ";"));
    all.push(("very deep functions", "() => ".repeat(100_000) + "1"));
    all.push(("very deep templates", "`${".repeat(50_000)));
    all.push(("very many signs", format!("let a = {}1", "!".repeat(200_000))));
    all.push(("a very long sum", format!("let a = {}1", "1 + ".repeat(300_000))));
    all.push(("very many numbers and nothing between them", format!("let a = [{}1]", "0.1".repeat(80_000))));
    all.push(("as long as may be: numbers", format!("let a = [{}1]", "1,".repeat(127_000))));
    all.push(("as long as may be: things", format!("let a = [{}1]; a.length", "{a:1},".repeat(42_000))));
    all.push(("as long as may be: things without an end", format!("let a = [{}", "{a:[1]},".repeat(31_000))));
    all.push(("as long as may be: words", format!("let a = [{}1]", "a b ".repeat(63_000))));
    all.push(("as long as may be: a function", format!("const f = () => {{ {} }}; f()", "x=1;".repeat(63_000))));
    all.push(("as long as may be: a block", format!("let x; {{ {} }}", "x=1;".repeat(63_000))));
    all.push(("as long as may be: marks", format!("let a = [{}]", "],[".repeat(84_000))));
    all.push(("as long as may be: texts", format!("let a = [{}1]", "'',".repeat(84_000))));
    all.push(("as long as may be: templates", format!("let a = [{}1]", "`${1}`,".repeat(36_000))));
    all.push(("a very long sum without a space", format!("let a = {}1", "1+".repeat(100_000))));
    all.push(("a very long chain", format!("let a = 'x'{}", ".trim()".repeat(300_000))));
    all.push(("a very long choice", format!("let a = {}1", "0 ? 1 : ".repeat(100_000))));
    all.push(("else if without end", format!("if (0) ; {}", "else if (0) ; ".repeat(50_000))));
    all.push(("a very long list", format!("const a = [{}]; a.length", "{ id: 1, name: 'x' }, ".repeat(300_000))));
    all.push(("a very long text", format!("const a = '{}'; a.length", "x".repeat(20_000_000))));
    all.push(("a very long remark", format!("/*{}*/ 1", "x".repeat(20_000_000))));
    all.push(("a remark that does not end", format!("/*{}", "x ".repeat(5_000_000))));
    all.push(("a text that does not end", format!("let a = `{}", "x ".repeat(5_000_000))));
    all.push(("very many statements", "let x = 1; x++;\n{ let y = x }\n".replace("let x", "var x").repeat(200_000)));
    all.push(("rubbish", (0..400_000u32).map(|i| char::from_u32(33 + i.wrapping_mul(2_654_435_761) % 600).unwrap_or('x')).collect()));
    all.push(("very many names", (0..100_000).map(|i| format!("const n{i} = {i};\n")).collect()));
    all
}

#[test]
fn a_stop_is_heard_at_once() {
    on_a_large_stack(|| {
        let per_ms = per_ms();
        let only = std::env::var("WF_LANG_ONLY").unwrap_or_default();
        let (mut worst, mut slow) = (0.0f64, Vec::new());
        let after = Duration::from_millis(std::env::var("WF_LANG_STOP").ok().and_then(|n| n.parse().ok()).unwrap_or(200));
        for (name, source) in hostile().iter().filter(|(n, _)| n.contains(&only)) {
            for piece in [usize::MAX, 4000] {
                let mut w = go(source, piece, after, Limits::default(), per_ms);
                // Once more when it was slow: memory that Windows hands out for the first time costs more than afterwards.
                if w.deaf.max(w.late) > 20.0 { let again = go(source, piece, after, Limits::default(), per_ms); if again.deaf.max(again.late) < w.deaf.max(w.late) { w = again; } }
                worst = worst.max(w.deaf).max(w.late);
                if w.deaf.max(w.late) > 10.0 || !only.is_empty() { println!("{name}{}: deaf {:.1} ms, late {:.1} ms, {:?} in all: {}", if piece == 4000 { ", in pieces" } else { "" }, w.deaf, w.late, w.whole, w.how.chars().take(90).collect::<String>()); }
                if w.deaf.max(w.late) > 20.0 * if cfg!(debug_assertions) { 4.0 } else { 1.0 } { slow.push(*name); }
                assert!(w.whole < Duration::from_secs(30), "{name} took {:?}", w.whole);
            }
        }
        println!("the longest that nothing was heard: {worst:.1} ms");
        assert!(slow.is_empty(), "too slow: {slow:?}");
    });
}

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16 }
    fn below(&mut self, n: usize) -> usize { self.next() as usize % n.max(1) }
    fn of<'a, T: ?Sized>(&mut self, all: &[&'a T]) -> &'a T { all[self.below(all.len())] }
}

const ODD: &[&str] = &[
    "0", "-0", "1", "-1", "2", "3.7", "-2.5", "NaN", "Infinity", "-Infinity", "1e308", "-1e308", "5e-324", "4294967295", "4294967296", "2147483648", "9007199254740993", "1e21", "1e-7", "0.1+0.2", "1e5", "255", "undefined", "null", "true", "false",
    "''", "' '", "'0'", "'abc'", "'ab,cd;ef gh'", "'åäö ÅÄÖ'", "'👍🏽 e\\u0301 ß ŉ İ'", "'\\u{1F600}'", "'$&$1$<a>$$'", "'x'.repeat(200)", "'12,5'", "' 0x1F '", "'2026-12-30T10:00:00Z'", "'2026-02-30'", "'%E5%zz'", "'\\n\\t\\0'", "'length'", "'__proto__'", "'constructor'", "'sv-SE'", "'NFD'",
    "[]", "[1]", "[3,1,2]", "['b','a','å',undefined,null,10,9]", "[[1,2],[3,[4,[5]]]]", "[,1,,2]", "Array(50).fill(7)", "same", "{}", "{a:1,b:{c:[1]}}", "{length:3,0:'x'}", "{valueOf(){return 7}}", "{toString(){return 'q'}}", "{toString(){throw 1}}", "{length:-1}", "{length:1e9}",
    "x=>x", "(a,b)=>a-b", "()=>{throw new Error('no')}", "()=>NaN", "function(){return this}", "async()=>1", "async()=>{throw 2}", "Math.max", "String", "click",
    "/a/", "/(\\w)(\\d)?/g", "/(?<n>\\d+)/", "/^$/gm", "/(?:)/g", "/[^\\s\\S]/", "/(a*)*b/", "/\\b/gu", "/(?<=a)b|(?!c)/gi", "/./sy", "new Date(0)", "new Date(NaN)", "new Date(8.64e15)", "new Date(2026,11,30,12)", "new Map([[1,2],['a',{}]])", "new Set([1,'1',NaN])", "new Error('e')", "new Map", "Symbol", "Math", "JSON", "console",
    "{style:'currency',currency:'SEK'}", "{maximumFractionDigits:3,minimumFractionDigits:99}", "{style:'percent'}", "{weekday:'long',month:'short'}", "{timeZone:'Nowhere/None'}", "{timeZone:'Asia/Tokyo',timeStyle:'long'}", "{numeric:true,sensitivity:'base'}",
];
const METHODS: &str = "at concat copyWithin drop entries every fill filter find findIndex findLast findLastIndex flat flatMap forEach includes indexOf join keys lastIndexOf length map next pop push reduce reduceRight reverse shift slice some sort splice take toArray toReversed toSorted toSpliced toString unshift values with charAt charCodeAt codePointAt endsWith localeCompare match matchAll normalize padEnd padStart repeat replace replaceAll search split startsWith substring substr toLowerCase toUpperCase trim trimStart trimEnd valueOf toFixed toPrecision toExponential toLocaleString add clear delete difference has intersection isDisjointFrom isSubsetOf isSupersetOf symmetricDifference union get getOrInsert getOrInsertComputed set test exec call apply bind hasOwnProperty getTime getFullYear getMonth getDate getDay getHours getTimezoneOffset setDate setMonth setFullYear setHours setMinutes setTime toISOString toJSON toDateString toTimeString toLocaleDateString toLocaleTimeString then catch finally getUTCDay setUTCHours nothing";
const FUNCTIONS: &str = "Object.keys Object.values Object.entries Object.assign Object.fromEntries Object.is Object.groupBy Object.hasOwn Map.groupBy Array.from Array.of Array.isArray String.fromCharCode String.fromCodePoint String.raw Number Number.isInteger Number.parseFloat parseInt parseFloat isNaN String Boolean Date.parse Date.UTC JSON.stringify JSON.parse Math.max Math.round Math.hypot Math.pow Math.clz32 Math.imul Math.fround Math.atan2 Math.sign Math.cbrt encodeURIComponent decodeURIComponent encodeURI decodeURI btoa atob structuredClone console.log console.table console.assert Promise.all Promise.any Promise.allSettled Promise.race Promise.resolve Promise.reject RegExp.escape Error TypeError RegExp Array Object Date Symbol setTimeout click nothing";
const WORDS: &[&str] = &[
    "let ", "const ", "var ", "function ", "f", "g", "x", "y", "a", "=>", "(", ")", "{", "}", "[", "]", ";", ",", ".", "?.", "...", "=", "==", "===", "+", "-", "*", "/", "%", "**", "++", "--", "+=", "&&", "||", "??", "??=", "!", "~", "<", ">", "<=", "<<", ">>>", "&", "|", "^", "?", ":", "\n", "\n", " ",
    "if ", "else ", "for ", "while ", "do ", "switch ", "case ", "default:", "break ", "continue ", "return ", "try ", "catch ", "finally ", "throw ", "new ", "typeof ", "delete ", "void ", "in ", "of ", "instanceof ", "async ", "await ", "this", "arguments", "class ", "yield ", "0", "1", "2.5", "1e3", "0x", "1_0", "'a'", "\"b\"", "`c${", "}`", "`", "'", "//", "/*", "*/", "/a/g", "/[/", "\\", "#", "@", "å", "👍", "\u{0}", "\u{2028}", "undefined", "null", "true", "console.log(", "i<3;i++)", "(let i=0;", "of [1,2])", "push(", "map(", "import ", "export ", "get ", "static ",
];

/// A script that nobody would write.
fn odd(d: &mut Dice, all: &[String]) -> String {
    let value = |d: &mut Dice| if d.below(9) == 0 { format!("[{},{}]", d.of(ODD), d.of(ODD)) } else { format!("({})", d.of(ODD)) };
    let some = |d: &mut Dice, all: &str| { let all: Vec<&str> = all.split(' ').collect(); d.of(&all).to_string() };
    match d.below(10) {
        0..=3 => {
            let mut s = String::from("const same = []; same.push(same, 1);\nconst t = f => { try { const r = f(); String(r); console.log(r); return r } catch (e) { return e.message } };\n");
            for _ in 0..1 + d.below(12) {
                let args = (0..d.below(4)).map(|_| value(d)).collect::<Vec<_>>().join(", ");
                s += &match d.below(8) {
                    0..=3 => format!("t(() => {}.{}({args}));\n", value(d), some(d, METHODS)),
                    4 => format!("t(() => {}{}({args}));\n", if d.below(3) == 0 { "new " } else { "" }, some(d, FUNCTIONS)),
                    5 => format!("t(() => {} {} {});\n", value(d), d.of(&["+", "-", "*", "/", "%", "**", "==", "===", "<", ">=", "&", "|", "<<", ">>>", "in", "instanceof", "&&", "??", ","]), value(d)),
                    6 => format!("t(() => {{ const o = {}; o[{}] = {}; o.length = {}; return o }});\n", value(d), value(d), value(d), value(d)),
                    _ => format!("t(() => {{ const {} = {}; return [a, b] }});\n", d.of(&["[a, ...b]", "{a, ...b}", "{length: a, 0: b = 3}", "[a = 1, [b] = [2]]"]), value(d)),
                };
            }
            s
        }
        4 if d.below(2) == 0 => {
            // Patterns of every kind on texts of every kind.
            let mut s = String::from("const t = f => { try { return String(f()) } catch (e) { return e.message } };\n");
            const PIECES: &[&str] = &["a", "b", "å", "👍", ".", "\\d", "\\w", "\\W", "\\s", "\\b", "\\B", "^", "$", "(", ")", "(?:", "(?=", "(?!", "(?<=", "(?<!", "(?<n>", "[", "]", "[^", "a-z", "-", "|", "*", "+", "?", "*?", "+?", "{2}", "{0,3}", "{2,}", "{,", "{99999}", "\\1", "\\2", "\\k<n>", "\\p{L}", "\\u{1F600}", "\\x4", "\\u00e5", "\\cA", "\\", "\\n", "(a|b)*", "(.*)*", "/"];
            for _ in 0..1 + d.below(6) {
                let p: String = (0..1 + d.below(9)).map(|_| d.of(PIECES)).collect();
                let flags: String = "gimsuy".chars().filter(|_| d.below(3) == 0).collect();
                let on: String = (0..d.below(30)).map(|_| d.of(&["a", "b", "ab", " ", "1", "å", "Å", "👍", "\\n", "_", "-", "."])).collect();
                s += &format!("t(() => {{ const r = new RegExp(String.raw`{p}`, '{flags}'), s = '{on}'; return [s.replace(r, '[$1$<n>$`]'), s.split(r, 9), s.match(r), r.exec(s), r.lastIndex, s.search(r), r.test(s)] }});\n");
            }
            s
        }
        4 => (0..1 + d.below(60)).map(|_| d.of(WORDS)).collect(),
        5 => (0..1 + d.below(80)).map(|_| char::from_u32(match d.below(4) { 0..=2 => 32 + d.below(95), _ => d.below(0x11_0000) } as u32).unwrap_or('\u{fffd}')).collect(),
        // What somebody wrote, with something else in some of its places.
        _ => {
            let mut s = all[d.below(all.len())].clone();
            for _ in 0..1 + d.below(5) {
                let place = |d: &mut Dice, s: &str| { let mut n = d.below(s.len() + 1); while !s.is_char_boundary(n) { n -= 1; } n };
                let (x, y) = (place(d, &s), place(d, &s));
                let (x, y) = (x.min(y), x.max(y).min(x.min(y) + d.below(60)));
                let y = (y..=s.len()).find(|n| s.is_char_boundary(*n)).unwrap_or(s.len());
                match d.below(7) {
                    0 => s.replace_range(x..y, ""), 1 => { let part = s[x..y].to_string(); let to = place(d, &s); s.insert_str(to, &part); } 2 => s.truncate(y),
                    3 => s.replace_range(x..y, d.of(WORDS)), 4 => s.insert_str(x, d.of(WORDS)), 5 => { let part = s[x..y].repeat(1 + d.below(300)); s.insert_str(y, &part); }
                    // A number in it becomes another.
                    _ => if let Some(n) = s[x..].find(|c: char| c.is_ascii_digit()) { let to = s[x + n..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |m| x + n + m); s.replace_range(x + n..to, d.of(&["0", "1", "1e3", "1e9", "2147483648", "(-1)", "0.5", "NaN"])); }
                }
            }
            s
        }
    }
}

#[test]
fn nothing_odd_ends_it_badly() {
    let minutes: f64 = std::env::var("WF_LANG_FUZZ").ok().and_then(|m| m.parse().ok()).unwrap_or(0.05);
    let first: u64 = std::env::var("WF_LANG_SEED").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
    let mut all: Vec<String> = hostile().into_iter().map(|(_, s)| s).filter(|s| s.len() < 2000).collect();
    all.extend(include_str!("node/programs.js").split("//# ").map(|p| p.split_once('\n').map_or("", |(_, p)| p).to_string()).filter(|p| !p.is_empty()));
    all.extend(include_str!("node/lines.js").lines().map(str::to_string));
    std::panic::set_hook(Box::new(|p| eprintln!("PANIC {p}")));
    let (began, all) = (Instant::now(), Rc::new(all));
    let (mut n, mut seed) = (0u64, first);
    let per_ms = per_ms();
    // Keeps each script in a file before it runs: what overflows the stack leaves no other trace.
    let told = std::env::var("WF_LANG_KEEP").is_ok();
    let most: f64 = std::env::var("WF_LANG_MOST").ok().and_then(|m| m.parse().ok()).unwrap_or(20.0);
    let mut bad = 0;
    while began.elapsed().as_secs_f64() < minutes * 60.0 {
        // A thread of its own for each thousand: what one overflows, the seed names.
        let texts: Vec<String> = all.to_vec();
        let (say, heard) = std::sync::mpsc::channel();
        std::thread::Builder::new().stack_size(STACK).spawn(move || {
            let (mut d, mut bad) = (Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1), Vec::new());
            for _ in 0..500 {
                let source = odd(&mut d, &texts);
                let piece = match d.below(3) { 0 => usize::MAX, 1 => 1 + d.below(12), _ => 1 + d.below(200) };
                let after = Duration::from_millis(5 + d.below(120) as u64);
                let limits = Limits { steps: 3_000_000, memory: 300 << 20, ..Limits::default() };
                if told { std::fs::write(concat!(env!("CARGO_TARGET_TMPDIR"), "/odd.js"), &source).unwrap(); }
                let once = || std::panic::catch_unwind(|| go(&source, piece, after, limits, per_ms));
                let most = most * if cfg!(debug_assertions) { 5.0 } else { 1.0 };
                match once() {
                    Err(_) => bad.push(format!("PANIC with seed {seed}, in pieces of {piece}:\n{source}")),
                    // Three times slow is no accident of what else the computer does.
                    Ok(w) if w.deaf > most && (0..2).all(|_| once().is_ok_and(|w| w.deaf > most)) => bad.push(format!("DEAF for {:.0} ms with seed {seed}, in pieces of {piece}:\n{source}", w.deaf)),
                    Ok(_) => {}
                }
            }
            let _ = say.send(bad);
        }).unwrap();
        let done = heard.recv_timeout(Duration::from_secs(120)).unwrap_or_else(|e| vec![format!("HANGS or breaks off, with seed {seed}: {e}. WF_LANG_KEEP=1 keeps the script")]);
        let hangs = done.first().is_some_and(|d| d.starts_with("HANGS"));
        for b in &done { println!("{}\n----", b.chars().take(20_000).collect::<String>()); }
        bad += done.len();
        n += 500;
        seed += 1;
        if n.is_multiple_of(20_000) { println!("{n} odd scripts, {bad} ended badly, {:?}", began.elapsed()); }
        if bad > 20 || hangs { break; }
    }
    println!("{n} odd scripts from seed {first} on, {bad} ended badly, {:?}", began.elapsed());
    assert_eq!(bad, 0);
}

/// Everything that can be done with a long text, a long list and the like, over and over until the stop comes. Takes some minutes:
/// cargo test --release -p wf-lang --test hostile -- --ignored --nocapture
#[test]
#[ignore]
fn everything_done_to_what_is_long() {
    let per_ms = per_ms();
    {
        const LONG: &[&str] = &["' '.repeat(2e7)", "'1'.repeat(2e7)", "'x'.repeat(2e7)", "'å,'.repeat(6e6)", "'\\n'.repeat(2e7)", "Array.from({ length: 1e6 }, (_, i) => i)", "Array.from({ length: 3e5 }, (_, i) => 'n' + i)", "new Set(Array.from({ length: 3e5 }, (_, i) => i))", "new Map(Array.from({ length: 2e5 }, (_, i) => ['k' + i, i]))", "Object.fromEntries(Array.from({ length: 2e5 }, (_, i) => ['k' + i, i]))"];
        const ARGS: &[&str] = &["", "'y'", "/\\s*y/g", "5", "s", "(a, b) => a < b", "1e7, 'ab'", "0, s"];
        const DONE: &[&str] = &["s + 1", "s + s", "`${s}!`", "s < 5", "s < s + 'a'", "s == 5", "s === s + ''", "s * 1", "-s", "~s", "!s", "5 in s", "'y' in s", "[...s]", "({ ...s })", "[s, s].join()", "s[1e7]", "s.length", "typeof s", "for (const x of s) { if (x === 'q') break }", "for (const x in s) { if (x === 'q') break }", "const [a, ...b] = s", "const { length, ...b } = s", "s.x = 1", "String(s)", "switch (s) { case 1: case 'a': }"];
        let one = move |long: &str| {
            let mut slow = Vec::new();
            let mut all: Vec<String> = DONE.iter().map(|d| d.to_string()).collect();
            for m in METHODS.split(' ') { all.extend(ARGS.iter().map(|a| format!("s.{m}({a})"))); }
            for f in FUNCTIONS.split(' ') { all.extend([format!("{f}(s)"), format!("{f}(s, 5)"), format!("{f}(5, s)"), format!("{f}(s, s)"), format!("new {f}(s)")]); }
            for what in all {
                let source = format!("const s = {long}; click(1); while (true) {{ try {{ {what} }} catch (e) {{ if (!(e instanceof Error)) throw e }} }}");
                let mut deaf = f64::MAX;
                for _ in 0..3 { let w = go(&source, usize::MAX, Duration::from_millis(60), Limits::default(), per_ms); deaf = deaf.min(w.deaf.max(w.late)); if deaf < 15.0 { break; } }
                if deaf > 20.0 { println!("{deaf:.0} ms: {what}   with {long}"); slow.push(what); }
            }
            slow.len()
        };
        let mut slow = 0;
        for some in LONG.chunks(3) {
            let all: Vec<_> = some.iter().map(|long| std::thread::Builder::new().stack_size(STACK).spawn(move || one(long)).unwrap()).collect();
            slow += all.into_iter().map(|t| t.join().unwrap()).sum::<usize>();
        }
        assert_eq!(slow, 0, "so many are too slow");
    }
}
