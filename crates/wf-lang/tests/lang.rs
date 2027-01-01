use std::cell::RefCell;
use std::rc::Rc;
use wf_lang::*;

#[derive(Default)]
struct World { said: RefCell<Vec<String>>, stop_after: RefCell<Option<usize>> }
struct Book { name: String, cells: RefCell<Vec<(String, Val)>> }
impl Object for Book {
    fn name(&self) -> String { format!("[workbook {}]", self.name) }
    fn get(&self, k: &str) -> Result<Val, Fault> { Ok(if k == "Name" { self.name.as_str().into() } else { Val::Undefined }) }
    fn set(&self, k: &str, v: Val) -> Result<(), Fault> { self.cells.borrow_mut().push((k.into(), v)); Ok(()) }
    fn call(&self, method: &str, a: Args, _: &Machine) -> Result<Val, Fault> { match method { "Range" => { let k = a.text(0, "a range")?; Ok(self.cells.borrow().iter().rev().find(|(x, _)| **x == *k).map_or(Val::Undefined, |(_, v)| v.clone())) } _ => Err(Fault::error("TypeError", format!("a workbook has no {method}"))) } }
    fn as_any(&self) -> &dyn std::any::Any { self }
}
impl Host for World {
    fn global(&self, name: &str) -> Option<Val> { match name { "click" | "files" | "open" | "each" | "say" => Some(Val::Native(name.into())), _ => None } }
    fn names(&self) -> Vec<&str> { vec!["click", "files", "open", "each", "say"] }
    fn call(&self, name: &str, a: Args, m: &Machine) -> Result<Val, Fault> {
        match name {
            "files" => Ok(Val::list((1..=3).map(|i| Val::map(vec![("name", format!("a{i}.txt").into()), ("size", (i * 100).into())])).collect())),
            "open" => Ok(Val::Object(Rc::new(Book { name: a.text(0, "what to open")?.to_string(), cells: RefCell::default() }))),
            "each" => { for i in 0..3 { m.call(&a.get(0), vec![Val::from(i)], a.line)?; } Ok(Val::Undefined) }
            _ => {
                let t = a.text(0, "what to click")?;
                if &*t == "Gone" { return Err(Fault::new("Gone is not there")); }
                if &*t == "No" { return Err(Fault::stop("the answer was no")); }
                self.said.borrow_mut().push(format!("{name} {t}"));
                Ok(Val::Bool(true))
            }
        }
    }
    fn print(&self, text: String) { self.said.borrow_mut().push(text); }
    fn rest(&self, _: f64) -> Result<(), Fault> { Ok(()) }
    fn pulse(&self) -> Result<(), Fault> { let mut s = self.stop_after.borrow_mut(); if let Some(n) = s.as_mut() { if *n == 0 { return Err(Fault::stop("stopped")); } *n -= 1; } Ok(()) }
}

fn on_a_large_stack(f: impl FnOnce() + Send + 'static) { std::thread::Builder::new().stack_size(STACK).spawn(f).unwrap().join().unwrap() }
fn value(src: &str) -> String { let m = Machine::new(Rc::new(World::default()), Limits::default()); let e = m.run(src); match e.failure { Some(f) => format!("! {}: {}", f.line, f.why), None => e.value.shown() } }
fn run(src: &str) -> (Vec<String>, Ended) { let w = Rc::new(World::default()); let e = Machine::new(w.clone(), Limits::default()).run(src); let s = w.said.borrow().clone(); (s, e) }

/// What somebody else in the program takes is not the script's fault.
#[test]
fn memory_that_others_take_is_not_counted() {
    struct Big(RefCell<Vec<Vec<u8>>>);
    impl Host for Big {
        fn global(&self, name: &str) -> Option<Val> { (name == "load").then(|| Val::Native("load".into())) }
        fn call(&self, _: &str, _: Args, _: &Machine) -> Result<Val, Fault> { self.0.borrow_mut().push(vec![1; 200 << 20]); Ok(Val::Undefined) }
        fn print(&self, _: String) {}
        fn rest(&self, _: f64) -> Result<(), Fault> { Ok(()) }
    }
    on_a_large_stack(|| {
        let limits = Limits { memory: 100 << 20, ..Limits::default() };
        let of = |src: &str| Machine::new(Rc::new(Big(RefCell::default())), limits).run(src).failure.map(|f| f.why);
        assert_eq!(of("load(); let n = 0; for (let i = 0; i < 9000; i++) n += i; load(); for (let i = 0; i < 9000; i++) n += i; n"), None);
        assert_eq!(of("const all = []; for (;;) all.push('x'.repeat(1e5) + all.length)").as_deref(), Some("the script used too much memory and was ended"));
    });
}

#[test]
fn values_as_in_javascript() {
    for (src, want) in [
        ("1 + 2 * 3 ** 2 % 5", "4"), ("'a' + 1 + true", "a1true"), ("0.1 + 0.2", "0.30000000000000004"), ("1 / 0", "Infinity"), ("'5' * '2'", "10"), ("[1,2] + ''", "1,2"), ("null ?? 'x'", "x"), ("0 || 'y'", "y"), ("0 ?? 'y'", "0"), ("typeof nothing", "undefined"), ("typeof files", "function"),
        ("'5' == 5", "true"), ("'5' === 5", "false"), ("null == undefined", "true"), ("NaN === NaN", "false"), ("!!'0'", "true"), ("-7 % 3", "-1"), ("7 >>> 1 | 8", "11"), ("~5", "-6"), ("1e21", "1e+21"), ("1_000_000", "1000000"), ("0xff", "255"), ("2 ** -1", "0.5"),
        ("let a = 1; a += 2; a++; a", "4"), ("let a = {b:{c:[1,2,{d:5}]}}; a.b.c[2].d", "5"), ("let a = {}; a.x ??= 3; a.x ||= 4; a.x &&= 5; a", "{\"x\":5}"), ("let a; a?.b.c.d", "undefined"), ("let a = {}; a.b?.()", "undefined"), ("let a = {f: null}; a.f?.x", "undefined"),
        ("const {a, b: {c = 7} = {}, ...rest} = {a: 1, d: 4, e: 5}; [a, c, rest]", "[1,7,{\"d\":4,\"e\":5}]"), ("const [x, , y = 9, ...z] = [1, 2, undefined, 4, 5]; [x, y, z]", "[1,9,[4,5]]"), ("let a = 1, b = 2; [a, b] = [b, a]; [a, b]", "[2,1]"), ("let o = {}; ({a: o.x, b: o['y']} = {a: 1, b: 2}); o", "{\"x\":1,\"y\":2}"),
        ("`a${1 + 1}b${`c${3}`}d`", "a2bc3d"), ("`${{a: 1}.a}`", "1"), ("'\\u00e5\\n\\x41'.length", "3"), ("'😀a'.length", "2"), ("[...'åäö'].reverse().join('')", "öäå"),
        ("const f = (a, b = a * 2, ...c) => a + b + c.length; f(1) + f(1, 1, 1, 1)", "7"), ("function f(n) { return n < 2 ? n : f(n - 1) + f(n - 2) } f(15)", "610"), ("(() => ({a: 1}))().a", "1"), ("(function (x) { return x * 2 })(4)", "8"), ("const o = {f(x) { return x + 1 }, 'a b': 2, [`k${1}`]: 3}; o.f(1) + o['a b'] + o.k1", "7"),
        ("let s = 0; for (let i = 0; i < 5; i++) { if (i == 1) continue; if (i == 4) break; s += i } s", "5"), ("let s = ''; for (const k in {a: 1, b: 2}) s += k; for (const c of 'xy') s += c; s", "abxy"), ("let i = 0; do { i++ } while (i < 3); while (true) { i++; if (i > 9) break } i", "10"),
        ("let n = 0; outer: for (const a of [1,2,3]) { for (const b of [1,2,3]) { if (b == 2) continue outer; if (a == 3) break outer; n += a * b } } n", "3"), ("const fs = []; for (let i = 0; i < 3; i++) fs.push(() => i); fs.map(f => f())", "[0,1,2]"), ("const q = [1]; for (const x of q) if (x < 5) q.push(x + 1); q", "[1,2,3,4,5]"),
        ("let r; switch (3) { case 1: r = 'a'; break; case 3: r = 'c'; case 4: r += 'd'; break; default: r = 'z' } r", "cd"), ("let r = 'n'; switch ('q') { default: r = 'z'; break; case 1: r = 1 } r", "z"),
        ("let r; try { null.x } catch (e) { r = e.message } finally { r += '!' } r", "Cannot read properties of null (reading 'x')!"), ("let r; try { throw new TypeError('bad') } catch ({name, message}) { r = name + message } r", "TypeErrorbad"), ("let r; try { throw 5 } catch { r = 1 } r", "1"),
        ("let e = new Error('x', {cause: 1}); [e instanceof Error, e.cause, `${e}`, [] instanceof Array, new Date() instanceof Date]", "[true,1,\"Error: x\",true,true]"), ("const f = () => { try { return 1 } finally { } }; f()", "1"),
        ("await Promise.all([1,2,3].map(async x => x * 2))", "[2,4,6]"), ("const v = await new Promise(r => setTimeout(r, 500)); v", "undefined"), ("await new Promise((ok, no) => ok(5))", "5"), ("files().then(f => f.length)", "3"), ("(() => { throw new Error('a') })().catch(e => e.message)", "a"), ("Promise.reject(new Error('no')).catch(e => 'caught ' + e.message)", "caught no"),
        ("var x = 1; { var x = 2; let y = 3 } x", "2"), ("function f() { if (true) { var z = 4 } return z } f()", "4"), ("undeclared = 5; undeclared", "5"), ("f(); function f() { return 1 }", "1"), ("let a = 5, b; b = a > 3 ? 'big' : 'small'; b", "big"), ("(1, 2, 3)", "3"), ("void 0", "undefined"), ("delete {a: 1}.a", "true"), ("'a' in {a: 1} && !('b' in {a: 1}) && 1 in [5, 6]", "true"),
        ("return 7; click('x')", "7"), ("let a = [3]\nlet b = 4\n;[a[0], b]", "[3,4]"), ("let x = 5\nlet y = x\n++y\ny", "6"), ("x = 4 / 2 / 1; y = /a\\/b/.test('a/b'); [x, y]", "[2,true]"), ("let s = 'a'\n// a comment\n/* more\n lines */ s += 'b'; s", "ab"),
    ] { assert_eq!(value(src), want, "{src}"); }
}

#[test]
fn texts_lists_and_the_rest_of_what_values_can_do() {
    for (src, want) in [
        ("'a,b,,c'.split(',')", r#"["a","b","","c"]"#), ("'a1b22c'.split(/\\d+/)", r#"["a","b","c"]"#), ("'a1b'.split(/(\\d)/)", r#"["a","1","b"]"#), ("'abc'.split('')", r#"["a","b","c"]"#), ("'a b c'.split(' ', 2)", r#"["a","b"]"#), ("'x-y-z'.replace('-', '+')", "x+y-z"), ("'x-y-z'.replaceAll('-', '+')", "x+y+z"), ("'x-y-z'.replace(/-/g, '+')", "x+y+z"),
        ("'John Smith'.replace(/(\\w+) (\\w+)/, '$2, $1 $$ $&')", "Smith, John $ John Smith"), ("'2026-12-30'.replace(/(?<y>\\d+)-(?<m>\\d+)-(?<d>\\d+)/, '$<d>/$<m>/$<y>')", "30/12/2026"), ("'a1b2'.replace(/\\d/g, d => d * 2)", "a2b4"), ("'abc'.replace(/b/, (m, i) => i)", "a1c"),
        ("'a1b22'.match(/\\d+/g)", r#"["1","22"]"#), ("'zzz'.match(/\\d+/g)", "null"), ("const m = 'inv 2026-117'.match(/(\\d+)-(\\d+)/); [m[0], m[1], m.index, m.length]", r#"["2026-117","2026",4,3]"#), ("const {groups: {y}} = 'y2026'.match(/y(?<y>\\d+)/); y", "2026"), ("const [, a, b] = 'k=v'.match(/(\\w)=(\\w)/); a + b", "kv"),
        ("[...'a1b2'.matchAll(/[a-z](\\d)/g)].map(m => m[1])", r#"["1","2"]"#), ("const re = /\\d/g; let m, n = 0; while ((m = re.exec('1a2b3')) !== null) n += Number(m[0]); n", "6"), ("'Invoice'.search(/v/)", "2"), ("/^a/i.test('Abc')", "true"),
        ("'abc'.slice(-2) + 'abc'.slice(0, -1) + 'abcdef'.substring(4, 1) + 'abcdef'.substr(-3, 2)", "bcabbcdde"), ("'abc'.at(-1) + 'abc'[0] + 'abc'.charAt(1)", "cab"), ("'5'.padStart(3, '0') + '5'.padEnd(3, 'ab')", "0055ab"), ("' a '.trim() + '|' + ' a '.trimEnd()", "a| a"), ("'ab'.repeat(3)", "ababab"), ("'åÄ'.toUpperCase() + 'ÅÄ'.toLowerCase()", "ÅÄåä"), ("'öga'.indexOf('ga') + 'banana'.lastIndexOf('a')", "6"), ("'abc'.includes('b') && 'abc'.startsWith('b', 1) && 'abc'.endsWith('c')", "true"), ("'a'.localeCompare('b') + 'b'.localeCompare('a')", "0"), ("'a'.charCodeAt(0) + String.fromCharCode(66)", "97B"),
        ("[3, 1, 10, 2].sort()", "[1,10,2,3]"), ("[3, 1, 10, 2].sort((a, b) => b - a)", "[10,3,2,1]"), ("['b', 'a', 'c'].toSorted().reverse()", r#"["c","b","a"]"#), ("[{n: 2}, {n: 1}].sort((a, b) => a.n - b.n)[0].n", "1"), ("[1, 2, 3, 4].filter(x => x % 2).map(x => x * x)", "[1,9]"), ("[1, 2, 3].reduce((a, b) => a + b)", "6"), ("[1, 2, 3].reduce((a, b) => ({...a, [b]: b * b}), {})", r#"{"1":1,"2":4,"3":9}"#), ("[[1, [2]], 3].flat()", "[1,[2],3]"), ("[[1, [2]], 3].flat(Infinity)", "[1,2,3]"), ("[1, 2].flatMap(x => [x, x])", "[1,1,2,2]"),
        ("const a = [1, 2, 3, 4, 5]; const cut = a.splice(1, 2, 'x'); [a, cut]", r#"[[1,"x",4,5],[2,3]]"#), ("const a = [1, 2]; a.push(3, 4); a.shift(); a.unshift(0); a.pop(); [a, a.length, a.indexOf(3), a.includes(9), a.at(-1)]", "[[0,2,3],3,2,false,3]"), ("[1, 2, 3].find(x => x > 1) + [1, 2, 3].findIndex(x => x > 1) + [1, 2, 3].findLast(x => x < 3)", "5"), ("[1, 2, 3].some(x => x > 2) && [1, 2].every(x => x > 0)", "true"), ("Array.from({length: 3}, (_, i) => i * 2)", "[0,2,4]"), ("[...Array(3).keys()]", "[0,1,2]"), ("new Array(2).fill('a')", r#"["a","a"]"#), ("[1, 2, 3].join('-') + [1, null, 2].join()", "1-2-31,,2"), ("['1', '2', '3'].map(Number)", "[1,2,3]"), ("[0, 1, '', 'a', null].filter(Boolean)", r#"[1,"a"]"#), ("let a = [1]; a[3] = 4; a.length = 5; [a.length, a[1]]", "[5,undefined]"), ("for (const [i, v] of ['a', 'b'].entries()) if (i) v", "undefined"),
        ("Object.entries({a: 1, b: 2}).map(([k, v]) => k + v)", r#"["a1","b2"]"#), ("Object.fromEntries([['a', 1], ['b', 2]])", r#"{"a":1,"b":2}"#), ("Object.assign({}, {a: 1}, null, {b: 2})", r#"{"a":1,"b":2}"#), ("Object.groupBy([1, 2, 3], x => x % 2 ? 'odd' : 'even')", r#"{"odd":[1,3],"even":[2]}"#), ("Object.keys('ab').length + Object.values([5, 6]).length", "4"), ("const c = {}; for (const w of ['a', 'b', 'a']) c[w] = (c[w] || 0) + 1; c", r#"{"a":2,"b":1}"#), ("({a: 1}).hasOwnProperty('a')", "true"),
        ("const m = new Map([['a', 1]]); m.set('b', 2).set('a', 3); [m.size, m.get('a'), [...m.keys()], m.has('z')]", r#"[2,3,["a","b"],false]"#), ("[...new Set([1, 1, 2])]", "[1,2]"), ("const s = new Set('aab'); s.delete('a'); [...s]", r#"["b"]"#), ("[...new Set([1, 2, 3]).intersection(new Set([2, 3, 4]))]", "[2,3]"), ("let t = 0; new Map([[1, 2]]).forEach((v, k) => t = v + k); t", "3"),
        ("Math.max(...[1, 5, 3]) + Math.min(4, 2) + Math.round(2.5) + Math.round(-2.5) + Math.floor(-1.5) + Math.trunc(1.9)", "7"), ("(1.005).toFixed(2) + (2.5).toFixed(0) + (1.45).toFixed(1) + (0).toFixed(2) + (-1.5).toFixed(0)", "1.0031.40.00-2"), ("(255).toString(16) + (5).toString(2) + (1234.5678).toPrecision(6) + 0.000001234", "ff1011234.570.000001234"), ("parseInt('42px') + parseInt('ff', 16) + parseFloat('3.14abc')", "300.14"), ("Number('') + Number('12') + Number(true)", "13"), ("[isNaN('x'), Number.isInteger(5), Number('1,5')]", "[true,true,NaN]"), ("(1234567.891).toLocaleString('en-US')", "1,234,567.891"), ("new Intl.NumberFormat('en-US', {style: 'currency', currency: 'USD'}).format(1234.5)", "$1,234.50"), ("(1234.5).toLocaleString('sv-SE', {style: 'currency', currency: 'SEK'})", "1\u{a0}234,50\u{a0}kr"),
        ("JSON.stringify({a: [1, 'x\"', null, undefined, () => 1], b: undefined, c: new Date(0)})", r#"{"a":[1,"x\"",null,null,null],"c":"1970-01-01T00:00:00.000Z"}"#), ("JSON.stringify({a: 1, b: [1, 2], c: {}}, null, 2)", "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ],\n  \"c\": {}\n}"), ("JSON.stringify({a: 1, b: 2}, ['b'])", r#"{"b":2}"#), ("JSON.parse('{\"a\": [1, {\"b\": null}]}').a[1].b", "null"), ("JSON.parse(JSON.stringify([1.5, -0, 1e100]))", "[1.5,0,1e+100]"),
        ("new Date('2026-12-30T10:00:00Z').toISOString()", "2026-12-30T10:00:00.000Z"), ("const d = new Date(2026, 0, 31); d.setMonth(1); [d.getMonth(), d.getDate(), d.getFullYear(), d.getDay()]", "[2,3,2026,2]"), ("const d = new Date(2026, 11, 30, 9, 5); d.toLocaleDateString('sv-SE') + ' ' + d.toLocaleTimeString('sv-SE', {hour: '2-digit', minute: '2-digit'})", "2026-12-30 09:05"), ("(new Date(2026, 1, 1) - new Date(2026, 0, 1)) / 86400000", "31"), ("new Date(2026, 11, 30).toLocaleDateString('en-US', {weekday: 'long', year: 'numeric', month: 'long', day: 'numeric'})", "Wednesday, December 30, 2026"), ("new Date('x').getTime()", "NaN"), ("new Date(2026, 1, 29) < new Date(2026, 2, 2)", "true"),
        ("encodeURIComponent('å & b/c')", "%C3%A5%20%26%20b%2Fc"), ("decodeURIComponent('%C3%A5')", "å"), ("btoa('hello!') + atob('aGk=')", "aGVsbG8hhi"), ("structuredClone({a: [1]}).a", "[1]"), ("const a = {b: 1}; const c = {...a, b: 2}; [a.b, c.b]", "[1,2]"),
    ] { assert_eq!(value(src), want, "{src}"); }
}

#[test]
fn what_is_wrong_is_told_so_that_it_can_be_mended() {
    for (src, want) in [
        ("let a = 1;\nclikc('x')", "! 2: ReferenceError: clikc is not defined. Did you mean click?"), ("'a'.contains('b')", "! 1: TypeError: the text \"a\" has no method 'contains'"), ("[1].filtre(x => x)", "! 1: TypeError: a list of 1 has no method 'filtre'. Did you mean filter?"), ("let x;\n\nx.y", "! 3: TypeError: Cannot read properties of undefined (reading 'y')"), ("const a = 1; a = 2", "! 1: TypeError: Assignment to constant variable 'a'."), ("for (const x of {a: 1}) x", "! 1: TypeError: an object with a is not iterable: use Object.entries, Object.keys or Object.values"),
        ("click({a: 1})", "! 1: TypeError: what to click should be a text, and is an object with a"), ("click('Gone')", "! 1: Error: Gone is not there"), ("function f() {\n  click('Gone')\n}\nf()", "! 2: Error: Gone is not there"), ("function f() { f() } f()", "! 1: RangeError: Maximum call stack size exceeded"), ("throw new Error('mine')", "! 1: Error: mine"), ("throw 'only text'", "! 1: only text"),
        ("let a = ;", "! 1: SyntaxError: a value was expected, and ';' stands there"), ("click('a'\nclick('b')", "! 2: SyntaxError: ')' was expected, and 'click' stands there"), ("class A {}", "! 1: SyntaxError: classes are not part of this language: use functions and objects"), ("const x = 'abc", "! 1: SyntaxError: a text without its last quote"), ("if (true) {", "! 1: SyntaxError: '}' was expected, and the end stands there"),
        ("JSON.parse('{a}')", "!"), ("new RegExp('(')", "! 1: SyntaxError: Invalid regular expression: /(/: Unterminated group"), ("[].reduce((a, b) => a)", "! 1: TypeError: Reduce of empty array with no initial value"), ("[1].map(5)", "! 1: TypeError: the number 5 is not a function"),
    ] { let got = value(src); assert!(got.starts_with(want), "{src}\n  got  {got}\n  want {want}"); }
}

/// What was nothing is said by its name, with what stands beside it.
#[test]
fn what_was_not_there_is_named() {
    for (src, want) in [
        ("const f = files();\nf[0].nmae.trim()", "2: … (reading 'trim'): f[0].nmae is undefined, and f[0] is an object with name, size. Did you mean name?"), ("const f = files(); f[7].name", "1: … (reading 'name'): f[7] is undefined, and f is a list of 3"), ("const f = files(); f.name.length", "1: … (reading 'length'): f.name is undefined, and f is a list of 3: f[0].name is the first one's"),
        ("files().find(f => f.size > 900).name", "1: … (reading 'name'): files(…).find(…) gave undefined"), ("'abc'.match(/x/)[0]", "1: Cannot read properties of null (reading '0'): match(…) gave null"), ("let o = {a: null}; o.a.b.c()", "1: Cannot read properties of null (reading 'b'): o.a is null"), ("files.length.x", "1: … (reading 'x'): files.length is undefined, and files is the function files. Call it: files(…)"),
        ("let o = {}; o.a.b = 5", "1: Cannot set properties of undefined (setting 'b'): o.a is undefined, and o is an empty object"), ("let o = {rows: []}; for (const r of o.rws) {}", "1: undefined is not iterable: o.rws is undefined, and o is an object with rows. Did you mean rows?"), ("const {name} = files().find(f => 0)", "1: Cannot destructure property 'name' of undefined: files(…).find(…) gave undefined"), ("Math.max(...files().sizes)", "1: undefined is not iterable: files(…).sizes is undefined"),
        ("const f = 5; f()", "1: f is not a function: it is the number 5"), ("files.map(f => f)", "1: the function files has no method 'map'. Call it: files(…)"), ("'a'.length()", "1: the text \"a\" has no method 'length': length is no function, write it without ()"), ("Math.rand()", "1: Math has no method 'rand'. Did you mean random?"), ("let n = '5'; n.toFixed(2)", "1: the text \"5\" has no method 'toFixed': Number(…) makes a number of it"), ("(5).padStart(2)", "1: the number 5 has no method 'padStart': String(…) makes a text of it"),
        ("function P(n) { this.n = n }\nP.prototype.hi = 1", "2: Cannot set properties of undefined (setting 'hi'): P.prototype is undefined, and P is the function P. Functions have none here: put what a thing can do into the thing itself"),
        ("const { map } = [1]; map(x => x)", "1: Array.prototype.map called on null or undefined: call it on the thing itself, like x.map(…)"),
        // Asking what it was does nothing a second time.
        ("let n = 0; const next = () => { n++; }; try { next().x } catch (e) { throw new TypeError(n + e.message) }", "1: 1… (reading 'x'): next(…) gave undefined"),
    ] { let want = want.replacen(": ", ": TypeError: ", 1).replace("… (reading", "Cannot read properties of undefined (reading"); assert_eq!(value(src), format!("! {want}"), "{src}"); }
}

/// Of a program in another language, or one written in a hurry, the first thing that has to be changed is told.
#[test]
fn what_is_meant_is_told() {
    for (src, want) in [
        ("for f in files():\n    click(f)", "1: '(' was expected, and 'f' stands there: write for (const x of list) { … }"), ("if x == 5:\n    click('a')", "1: '(' was expected, and 'x' stands there: what is asked stands in ( ), and what is done in { }"), ("def go(x):\n    return x", "1: a new line or ; was expected, and 'go' stands there: write function name(…) { … }"), ("if (true): click('a')", "1: a value was expected, and ':' stands there: what is done stands in { }"),
        ("let s = f'a {1}'", "1: a new line or ; was expected, and the text \"a {1}\" stands there: a text with values in it is written `…${value}…`"), ("from datetime import date", "1: a new line or ; was expected, and 'datetime' stands there: nothing can be imported, everything there is stands ready"), ("if (not true) click('a')", "1: ')' was expected, and 'true' stands there: write ! for it"),
        ("functoin add(a) { return a }", "1: a new line or ; was expected, and 'add' stands there. Did you mean function instead of functoin?"), ("function f(a) {\n  retrun a\n}", "2: a new line or ; was expected, and 'a' stands there. Did you mean return instead of retrun?"),
        ("click('it's here')", "1: ')' was expected, and 's' stands there: the text ended before it. A quote inside of a text is written \\' or \\\""), ("const a = [\n  1, 2,\n  3\nclick('a')", "4: ']' was expected, and 'click' stands there: the [ of line 1 is still open"), ("click({\n  a: 1;\n})", "2: '}' was expected, and ';' stands there: the { of line 1 is still open"),
    ] { let want = want.replacen(": ", ": SyntaxError: ", 1); assert_eq!(value(src), format!("! {want}"), "{src}"); }
}

#[test]
fn the_host_is_the_only_way_out_and_can_end_it() {
    let (said, e) = run("for (const f of files()) if (f.size > 100) click(f.name);\nclick('last')");
    assert_eq!(said, ["click a2.txt", "click a3.txt", "click last"]);
    assert_eq!((e.ran, e.value.shown()), (2, "true".into()));
    // A no ends the script: nothing of the script's own can catch it, and nothing after it is done.
    let (said, e) = run("try { click('a'); click('No'); } catch (e) { click('b') } finally { click('c') }\nclick('d')");
    assert_eq!(said, ["click a"]);
    let f = e.failure.unwrap();
    assert!(f.stopped && f.left.ends_with("click('d')") && f.why == "the answer was no", "{f:?}");
    let (said, e) = run("click('a'); click('Gone'); click('b')");
    assert_eq!((said, e.ran, e.failure.unwrap().left), (vec!["click a".into()], 1, "click('Gone'); click('b')".into()));
    // Its own things.
    assert_eq!(value("const b = open('Budget.xlsx'); b.A1 = 5; b['A2'] = 6; b.A2 += 1; [b.Name, b.Range('A1'), `${b}`]"), r#"["Budget.xlsx",5,"[workbook Budget.xlsx]"]"#);
    assert_eq!(value("let s = 0; each(i => s += i); s"), "3");
    // Names last from one script to the next.
    let m = Machine::new(Rc::new(World::default()), Limits::default());
    m.run("const n = 5; function twice(x) { return x * 2 }");
    assert_eq!(m.run("const n2 = twice(n); n2").value.shown(), "10");
    let e = m.run("const n = 6");
    assert_eq!((e.value.shown(), e.named.as_deref()), ("6".into(), Some("n")));
}

#[test]
fn nothing_goes_on_for_ever() {
    on_a_large_stack(|| {
        let few = Limits { steps: 1_000_000, ..Limits::default() };
        let run = |s: &str| Machine::new(Rc::new(World::default()), few).run(s).failure.expect(s);
        for s in ["while (true) {}", "for (;;) { try { while (true) {} } catch {} }", "let s = 'x'; while (true) s += s", "let a = [1]; for (const x of a) a.push(x)", "[1].map(function f() { while (1); })"] { assert!(run(s).stopped, "{s}"); }
        assert!(!run("let f = () => f(); f()").stopped);
        assert!(!run(&format!("let a = {}1{}", "[".repeat(5000), "]".repeat(5000))).stopped);
        assert_eq!(value("let a = []; a.push(a); let r; try { JSON.stringify(a) } catch (e) { r = e.message } [(a + '').length < 1000, r]"), r#"[true,"Converting circular structure to JSON"]"#);
        let w = Rc::new(World::default());
        *w.stop_after.borrow_mut() = Some(100);
        assert_eq!(Machine::new(w, Limits::default()).run("while (true) {}").failure.unwrap().why, "stopped");
    });
}

/// The heart of it: whatever the size of the pieces the model writes, the same things are done in the same order, and as early as can be.
#[test]
fn a_script_runs_while_it_is_being_written() {
    let src = "const all = files();\nfor (const f of all) { if (f.size >= 200) click(`${f.name} {}`); }\nfunction late() { return later() }\nconst x = late();\nfunction later() { return 'å\\'; click(\"no\")' }\nif (x) click('yes'); else click('no');\n// the end\nsay(x.length); x";
    let whole = run(src);
    for size in 1..60 {
        let w = Rc::new(World::default());
        let mut at = src.as_bytes().chunks(size).map(|c| c.to_vec()).collect::<Vec<_>>().into_iter();
        let mut half = Vec::new();
        let e = Machine::new(w.clone(), Limits::default()).run_while(&mut || { let Some(c) = at.next() else { return Ok(None) }; half.extend(c); let n = match std::str::from_utf8(&half) { Ok(_) => half.len(), Err(e) => e.valid_up_to() }; Ok(Some(String::from_utf8(half.drain(..n).collect()).unwrap())) });
        assert_eq!((w.said.borrow().clone(), e.value.shown(), e.ran, e.failure), (whole.0.clone(), whole.1.value.shown(), whole.1.ran, None), "in pieces of {size}");
    }
    assert_eq!(whole.0, ["click a2.txt {}", "click a3.txt {}", "click yes", "say 15"]);
    // Each is done as soon as its ; is there, and nothing of what the model had not finished when it broke off.
    let w = Rc::new(World::default());
    let seen = RefCell::new(Vec::new());
    let mut parts = ["click('a');", " click('b'", ");\ncli", "ck('c')", "\nclick('d"].into_iter();
    let e = Machine::new(w.clone(), Limits::default()).run_while(&mut || { seen.borrow_mut().push(w.said.borrow().len()); parts.next().map(|p| Some(p.into())).ok_or(Fault::stop("cut off")) });
    assert_eq!(*seen.borrow(), [0, 1, 1, 2, 2, 3]);
    let f = e.failure.unwrap();
    assert_eq!((w.said.borrow().len(), f.stopped, f.left.as_str()), (3, true, "click('d"));
    // A mistake far down does not undo or hinder what stands before it.
    let (said, e) = run("click('a');\nclick('b');\nlet = = 3;\nclick('c')");
    assert_eq!((said.len(), e.failure.as_ref().unwrap().line, e.failure.unwrap().left.contains("click('c')")), (2, 3, true));
}

/// What was done by the time each piece of the script was asked for, and how it ended.
fn piece_by_piece(parts: &[&str], cut_off: bool) -> (Vec<(usize, String)>, Vec<String>, Ended) {
    let w = Rc::new(World::default());
    let (seen, mut i, mut said) = (RefCell::new(Vec::new()), 0, 0);
    let e = Machine::new(w.clone(), Limits::default()).run_while(&mut || {
        let new = w.said.borrow().get(said..).unwrap_or_default().join(", ").replace("click ", "");
        if !new.is_empty() { seen.borrow_mut().push((i, new)); }
        said = w.said.borrow().len();
        i += 1;
        match parts.get(i - 1) { Some(p) => Ok(Some(p.to_string())), None if cut_off => Err(Fault::stop("cut off")), None => Ok(None) }
    });
    let all = w.said.borrow().clone();
    (seen.into_inner(), all, e)
}

/// Inside of a block that is still open each statement is done as soon as it is whole, and only in the branch that applies.
#[test]
fn blocks_run_while_they_are_being_written() {
    let as_seen = |parts: &[&str]| { let (seen, _, e) = piece_by_piece(parts, false); assert_eq!(e.failure, None, "{parts:?}"); seen.into_iter().map(|(i, s)| format!("{i} {s}")).collect::<Vec<_>>() };
    assert_eq!(as_seen(&["if (files().length > 2) {", " click('a')", "; click('b'", ");", " }", " else { click('c'); }", " click('d');"]), ["3 a", "4 b", "7 d"]);
    assert_eq!(as_seen(&["if (files().length > 9) {", " click('a');", " } else {", " click('b');", " click('c');", " }"]), ["4 b", "5 c"]);
    // The first round runs with the text, the others when the block closes.
    assert_eq!(as_seen(&["for (const f of files()) {", " click(f.name);", " if (f.size == 200) {", " click('two');", " }", " click('end');", " }", " click('after');"]), ["2 a1.txt", "6 end", "7 a2.txt, two, end, a3.txt, end", "8 after"]);
    assert_eq!(as_seen(&["let i = 0; while (i++ < 2) {", " click('w' + i);", " }"]), ["2 w1", "3 w2"]);
    assert_eq!(as_seen(&["do { click('once');", " click('more'); }", " while (false);", " click('after');"]), ["1 once", "2 more", "4 after"]);
    // Out of the loop at once; the rest of its block is only read.
    assert_eq!(as_seen(&["for (const f of files()) {", " click(f.name); break;", " click('never');", " }", " click('after');"]), ["2 a1.txt", "5 after"]);
    assert_eq!(as_seen(&["try { click('a');", " click('Gone');", " click('never'); }", " catch (e) {", " click(e.message);", " }", " finally { click('last');", " click('x'); }"]), ["1 a", "5 Gone is not there", "7 last", "8 x"]);
    assert_eq!(as_seen(&["switch (files().length) { case 1: click('one');", " break; case 3:", " click('three');", " break; default: click('none');", " } click('after');"]), ["3 three", "5 after"]);
    assert_eq!(as_seen(&["out: for (const a of [1, 2]) { for (const b of [1, 2]) {", " click(a + '-' + b);", " if (a + b > 2) break out;", " } }", " click('after');"]), ["2 1-1", "4 1-2", "5 after"]);
    // What stands in a function is only read until it is called, and one that is called before it is written is waited for.
    assert_eq!(as_seen(&["function go(x) { click(x);", " click('!'); }", " go('a');", " later();", " click('b');", " function later() { click('later'); }", " click('c');"]), ["3 a, !", "6 later, b", "7 c"]);
}

/// What is left is told down to the statement inside of the block, and which round of which loop it was in.
#[test]
fn a_script_that_breaks_off_stops_where_it_is() {
    let broken = |parts: &[&str], cut: bool| { let (_, said, e) = piece_by_piece(parts, cut); let f = e.failure.expect("it fails"); (said.join(", ").replace("click ", ""), f.line, f.left, f.rounds) };
    assert_eq!(broken(&["click('a');\nif (true) {\n  click('b');\n  click('c"], true), ("a, b".into(), 4, "click('c".into(), vec![]));
    assert_eq!(broken(&["for (const f of files()) {\n  click(f.name);\n  cl"], true), ("a1.txt".into(), 3, "cl".into(), vec![(1, 1)]));
    // Something in the second round, with the rest of the script there.
    assert_eq!(broken(&["for (const f of files()) {\n  click(f.name);\n  if (f.size == 200) click('Gone');\n}\nclick('z');"], false), ("a1.txt, a2.txt".into(), 3, "click('Gone');\n}\nclick('z');".into(), vec![(1, 2)]));
    // What can not be read further down does not hinder what stands before it, in the block too.
    assert_eq!(broken(&["if (true) {\n  click('a');\n  let = 5;\n  click('b');\n}"], false), ("a".into(), 3, "let = 5;\n  click('b');\n}".into(), vec![]));
    let (_, said, e) = piece_by_piece(&["try { click('a');", " click('No'); click('b') }", " finally { click('c'); }"], false);
    assert_eq!((said, e.failure.map(|f| (f.stopped, f.left))), (vec!["click a".to_string()], Some((true, "click('No'); click('b') }".into()))));
}

#[test]
fn fast_enough_that_nobody_notices() {
    on_a_large_stack(|| {
        let t = std::time::Instant::now();
        assert_eq!(value("let s = 0; for (let i = 0; i < 300000; i++) { s += i % 7 } s"), "899997");
        let loops = t.elapsed();
        let t = std::time::Instant::now();
        assert_eq!(value("const m = {}; for (let i = 0; i < 50000; i++) { const k = 'k' + (i % 20000); m[k] = (m[k] ?? 0) + 1 } Object.keys(m).length"), "20000");
        let tables = t.elapsed();
        let t = std::time::Instant::now();
        assert_eq!(value("const rows = Array.from({length: 50000}, (_, i) => ({id: i, v: (i * 7919) % 50021})); rows.sort((a, b) => a.v - b.v); rows.filter(r => r.v > 100).map(r => r.id).length"), "49899");
        println!("300,000 rounds {loops:?}, 50,000 counts {tables:?}, 50,000 rows made, sorted and filtered {:?}", t.elapsed());
    });
}

#[test]
fn what_the_language_has_of_its_own_is_known() {
    for n in ["Math", "parseInt", "JSON", "NaN", ".trim", ".map", ".toFixed", ".getTime", ".test"] { assert!(is_known(n), "{n}"); }
    for n in ["press", "Math.max", "", ".", ".open", ".press", "math", ".constructor", ".call", ".apply"] { assert!(!is_known(n), "{n}"); }
}
