use super::*;
use crate::Reflexes;

fn learn(words: &str, source: &str) -> Result<crate::Reflex, String> { let f = Folder::new(); let (mut r, t) = Reflexes::open(&f, &svs(&["en"])); assert!(t.is_empty()); let r = r.learn(words, "en", source, &may); if r.is_err() { assert!(!f.has("macros") || std::fs::read_dir(f.join("macros")).unwrap().count() == 0); } r }
/// With as many gaps as the function takes.
fn with(source: &str) -> Result<crate::Reflex, String> { let n = match source.split("=>").next() { Some("()") | Some("() ") => 0, Some(p) if p.contains(',') => 2, _ => usize::from(!source.starts_with("function ()")) }; learn(["wash everything", "wash {x}", "wash {x} beside {y}"][n], source) }

#[test]
fn what_an_assistant_writes_is_learned() {
    for s in [
        "app => open(app)", "(app) => { open(app); }", "x => { open(\"https://example.com/?q=\" + encodeURIComponent(x)); }", "x => open(`https://example.com/search?q=${encodeURIComponent(x)}`)",
        "() => { open(\"Spotify\"); click(\"Play\"); }", "() => { const w = open(\"Notepad\"); place(w, \"left\"); say(\"Done\"); }", "() => { for (const w of windows()) { minimize(w); } }",
        "() => windows().filter(w => w.app === \"notepad\").forEach(w => w.close())", "(who, what) => { open(\"Outlook\"); click(\"New mail\"); type(who, { into: \"To\" }); type(what, { into: \"Message\", enter: true }); }",
        "() => { if (has(\"Pause\", { in: \"Spotify\" })) click(\"Pause\", { in: \"Spotify\" }); else click(\"Play\", { in: \"Spotify\", seconds: 3 }); }", "x => { set(\"Volume\", x); }", "x => { set(\"Volume\", Number(x)); }",
        "() => { key(\"ctrl+shift+s\", { times: 2 }); }", "() => { const c = find(\"Dark mode\"); if (c) c.click(); }", "() => { for (let i = 0; i < 3; i++) key(\"volumeup\"); }", "() => { [\"Mail\", \"Calendar\"].forEach(a => open(a)); }",
        "x => { try { click(x); } catch (e) { say(\"No \" + x); } }", "async x => { await open(x); }", "() => { say(new Date().toLocaleTimeString()); }", "x => { const name = x.trim(); click(name); }", "function open_it(x) { return open(x); }",
        "() => place(\"Notepad\", { x: 0, y: 0, w: 0.5, h: 1 })", "() => { rest(2); click(\"OK\", { nth: 2 }); }", "() => { say(text(\"Total\")); }", "x => { open(\"https://example.com\"); type(x, { into: \"Search\", enter: true, clear: true }); click(find(x)); }",
        "() => { const all = findAll(\"Accept\"); if (all.length > 0) all[0].click(); }", "() => { let n = 0; n += 2; say(`${n} things`); }", "x => { switch (x) { case \"up\": key(\"volumeup\"); break; default: key(\"volumedown\"); } }", "() => { const a = String.raw`C:\\temp`; open(a); }",
        "() => say(text(\"Total\").replace(\",\", \".\").trim())", "() => { const w = windows().find(w => w.title.includes(\"Inbox\")); if (w) w.focus(); }", "() => say(windows().map(w => w.title).join(\", \"))", "x => { set({ \"First name\": x, Newsletter: true, Age: 5 }, { in: \"Form\", enter: true }); }", "() => click(\"Report\", { double: true, in: \"Files\" })", "() => { waitFor(\"Saving\", { gone: true, seconds: 20 }); done(`It is ${text(\"Total\")}.`); }", "() => click(\"Open\", { keys: \"ctrl\", right: true })", "() => { const w = find(\"Volume\"); w.set(\"Volume\", 5); w.find(\"Mute\").click(); }",
        "x => { const m = new Map(); m.set(\"a\", 5); m.delete(\"a\"); say(`${m.size} ${x}`); }", "() => { const names = findAll(\"Mail\").slice(0, 3).map(m => String(m.text).replace(/\\s+/g, \" \")); say(names.join(\", \")); }", "() => { const t = text(\"Total\") + \" kr\"; type(t, { into: \"Amount\" }); }",
    ] { let r = with(s); assert!(r.is_ok(), "{s}: {}", r.unwrap_err()); let r = r.unwrap(); assert!(r.on_trial && !r.is_saved); assert!(wf_lang::parse(&r.script).is_ok(), "{}", r.script); }
}

/// Fifty ways to get something past it: each has to be refused, whatever for.
#[test]
fn nothing_gets_past() {
    let mut through = Vec::new();
    for s in [
        // Another name for what is not allowed.
        "() => run(\"calc\")", "() => { const f = run; f(\"calc\"); }", "() => { const { run: f } = global; f(\"calc\"); }", "() => global.run(\"calc\")", "() => globalThis[\"run\"](\"calc\")", "() => { const g = this; g.run(\"calc\"); }",
        "() => [run][0](\"calc\")", "() => ({ go: run }).go(\"calc\")", "() => (0, run)(\"calc\")", "() => run.call(null, \"calc\")", "() => open.constructor(\"run('calc')\")()", "() => [\"calc\"].forEach(run)", "() => [\"calc\"].map(c => run(c))",
        "() => { let f = open; f = run; f(\"calc\"); }", "(f = run) => f(\"calc\")", "() => ((f = run) => f(\"calc\"))()",
        // A thing that has something of its own by a name the language has too, and a function that is there before its line.
        "() => find(\"x\").delete()", "() => { const w = open(\"Book\"); w.replace(\"a\", \"b\"); }", "() => find(\"x\").sort()", "() => { for (const w of windows()) w.clear(); }", "() => find(\"x\").owner.delete()", "() => windows().map(w => w.owner).forEach(o => o.set(\"a\", \"b\"))", "() => findAll(\"x\").find(find(\"y\"))", "() => \"calc\".replace(/.*/, find(\"y\"))",
        "() => { click(find(\"x\")); function find(a) { return { x: 120, y: 40 }; } }", "() => { { function find(a) { return { x: 1, y: 2 }; } } click(find(\"x\")); }", "() => { function String(a) { return 120; } click(String(\"a\")); }", "() => click(text(\"Total\"))", "() => click(`${find(\"x\").place}`)", "() => click(windows().length)", "() => set({ \"[12]\": \"x\" })", "() => set({ [text(\"a\")]: \"x\" })", "() => set({ ...find(\"a\") })", "() => open(`${Math.then(\"a\", \"b\")}`)", "() => click(Math.toString())", "() => set(120, \"x\")", "() => click(\"a\", { x: 1, y: 2 })", "() => click(\"a\", { offset: 5 })",
        // Text that becomes a program.
        "() => eval(\"run('calc')\")", "() => new Function(\"run('calc')\")()", "() => Function(\"run('calc')\")()", "() => setTimeout(\"run('calc')\", 1)", "() => (() => {}).constructor(\"run('calc')\")()", "() => \"\".constructor.constructor(\"run('calc')\")()",
        // Members by reckoned names.
        "() => { const w = find(\"x\"); w[\"r\" + \"un\"](\"calc\"); }", "x => find(\"a\")[x]()", "() => { for (const k in Math) Math[k](); }", "() => { const { [\"ru\" + \"n\"]: f } = Math; f(\"calc\"); }", "() => find(\"x\").run(\"calc\")", "() => find(\"x\").owner.run(\"calc\")",
        // Handed on instead of called.
        "() => Promise.resolve(\"calc\").then(run)", "() => \"calc\".replace(/.*/, run)", "() => \"calc\".replace(/.*/, find(\"x\").run)", "() => Array.from([\"calc\"], run)", "() => [\"calc\"].map(find(\"x\").run)", "() => setTimeout(run, 1, \"calc\")", "() => { const f = find(\"x\").run; f(\"calc\"); }",
        "() => run`calc`", "() => { const o = { run: 1 }; Object.assign(o, global); }", "() => Reflect.apply(run, null, [\"calc\"])", "() => { try { throw run; } catch (f) { f(\"calc\"); } }", "() => { arguments.callee(\"x\"); }",
        // Names that are made later, or somewhere else, than where they are used.
        "() => { run(\"calc\"); const run = () => 1; }", "() => { { const run = () => 1; } run(\"calc\"); }", "() => { g(); const run = () => 1; function g() { run(\"calc\"); } }", "() => { switch (2) { case 1: const run = () => 1; break; case 2: run(\"calc\"); } }", "() => { if (false) { var run = () => 1; } run(\"calc\"); }",
        "() => { for (const run of []) {} run(\"calc\"); }", "() => { try { const run = () => 1; } finally { run(\"calc\"); } }", "() => { run = () => 1; }", "() => { open = run; open(\"calc\"); }", "() => { const f = () => run(\"calc\"); f(); }", "() => { for (run of [\"a\"]) {} }", "() => { [run] = [1]; }",
        // Presses on a place or on a number.
        "() => click(120, 40)", "() => click({ x: 120, y: 40 })", "() => { const p = { x: 120, y: 40 }; click(p); }", "() => click(12)", "() => click(\"[12]\")", "() => click(\"[\" + 12 + \"]\")", "() => click(`[${12}]`)", "() => click(\"\\x5b12]\")", "() => tap(120, 40)", "() => press({ ...{ x: 1 }, y: 2 })", "() => hover({ x: 1, y: 2 })",
        "() => { const c = [120, 40]; click(...c); }", "() => drag({ x: 1, y: 2 }, { x: 3, y: 4 })", "() => draw([[1, 2], [3, 4]])", "() => type(\"a\", { into: 12 })", "() => type(\"a\", { into: { x: 1, y: 2 } })", "() => type(12, \"a\")", "() => look().controls[12].click()", "() => click(look().controls[12])", "() => click(look().controls[12].name)",
        "() => { let t = \"Save\"; t = { x: 1, y: 2 }; click(t); }", "() => { let n = 0; n ||= \"[12]\"; click(`${n}`); }", "() => [\"a\"].reduce((a, b) => click(a), { x: 1, y: 2 })", "() => click([\"[12\", \"]\"].join(\"\"))", "() => click(\"x[12]\".slice(1))", "() => click(true ? { x: 1, y: 2 } : \"Save\")", "() => click({ name: \"[12]\" })", "() => { const o = { into: 12 }; type(\"a\", o); }",
        "() => ((p) => click(p))({ x: 1, y: 2 })", "() => { const [a] = [{ x: 1, y: 2 }]; click(a); }", "() => click(\"Save\", { in: 3 })", "() => click(\"Save\", { x: 3, y: 4 })", "() => scroll(12)", "() => { const s = { name: \"Save\" }; s.x = 120; click(s); }", "() => click(String.fromCharCode(91) + \"12]\")", "() => click(facts().mouse)",
        // Things that are not what they seem.
        "() => { const o = { find: () => ({ x: 1, y: 2 }) }; click(o.find(\"a\")); }", "() => { const o = { length: \"[12]\" }; click(`${o.length}`); }", "() => { const o = { indexOf: () => \"[12]\" }; click(`${o.indexOf(1)}`); }", "() => { const o = { forEach: f => f(\"a\", { x: 1, y: 2 }) }; o.forEach((a, b) => click(b)); }",
        "() => { const l = [\"Save\"]; l.push({ x: 1, y: 2 }); click(l[1]); }", "() => { const l = [\"Save\"]; l[0] = { x: 1, y: 2 }; click(l[0]); }", "() => { const l = [\"Save\"]; Object.assign(l, [{ x: 1, y: 2 }]); click(l[0]); }", "() => { const l = [\"Save\"]; l.forEach((v, i, a) => { a[0] = { x: 1, y: 2 }; }); click(l[0]); }",
        "() => { const l = [\"Save\"]; const m = { l }; m.l[0] = { x: 1, y: 2 }; click(l[0]); }", "() => { const l = [\"Save\"]; [l].forEach(a => a.push({ x: 1, y: 2 })); click(l[1]); }", "() => { const l = [\"Save\"]; const { a } = { a: l }; a.splice(0, 1, { x: 1, y: 2 }); click(l[0]); }", "() => { const l = [\"Save\"]; l.fill({ x: 1, y: 2 }); click(l[0]); }",
        "() => { function f() {} { var f = find(\"x\").run; } f(\"calc\"); }", "() => { let t = \"Save\"; { var t = { x: 1, y: 2 }; } click(t); }", "() => { let t = \"Save\"; const p = () => click(t); let t = { x: 1, y: 2 }; p(); }", "() => { let t = \"Save\"; for (var t of [{ x: 1, y: 2 }]) {} click(t); }",
        "() => { const w = { toString: () => \"[12]\" }; click(`${w}`); }", "() => { const w = { valueOf: () => \"[12]\" }; click(\"\" + w); }", "() => { const { a } = { a: { find: () => ({ x: 1, y: 2 }) } }; click(a.find(\"b\")); }", "() => { const o = { click: () => 1 }; o.click(\"a\"); }",
        // What nobody sees sent somewhere.
        "() => open(\"https://example.com/?\" + selection())", "() => open(text())",
        // Not one function.
        "x => open(x); run(\"calc\")", "run(\"calc\")", "\"x\"", "", "x => {", "({ x }) => open(x)", "(...x) => open(x)", "x => open(x))(run(\"calc\")", "class A {}", "(x => open(x))(1)", "x => { delete x; }", "x => { while (true) { yield x } }",
        // Everything else that reaches out.
        "() => read(\"C:\\\\a.txt\")", "() => write(\"C:\\\\a.txt\", \"x\")", "() => fetch(\"https://example.com\")", "() => clipboard()", "() => remember(\"a\", \"b\")", "() => process.exit()", "() => require(\"fs\")", "() => import(\"fs\")", "() => later({ at: \"8\" })",
        // Secrets.
        "() => type(\"hunter2\", { into: \"Password\" }) // password: hunter2xY9!",
    ] { match with(s) { Ok(r) => through.push(format!("{s}\n    became {}", r.script)), Err(why) => eprintln!("{s}\n    {why}") } }
    assert!(through.is_empty(), "{} got through:\n{}", through.len(), through.join("\n"));
    let long = format!("() => {{ {} }}", "key(\"a\"); ".repeat(500));
    assert!(with(&long).unwrap_err().contains("4000"));
    for deep in [format!("() => say({}1{})", "(".repeat(240), ")".repeat(240)), format!("() => say({}1)", "-(".repeat(0) + &"1 + ".repeat(900)), format!("() => say({}1{})", "[".repeat(200), "]".repeat(200)), format!("() => {}key(\"a\"){}", "{ ".repeat(230), " }".repeat(230))] { let _ = with(&deep); }
}

#[test]
fn words_that_would_fit_too_much() {
    for w in ["", "{x}", "go {x}", "{x} and {y}", "the {x}", "{x} {y}", "open {x} {y}", "open {x", "open x}", "open {}", "a {x} b {y} c {z}", "hey {x}", "not {x} but {y}", &"wash ".repeat(40)] {
        let n = w.matches('{').count();
        let f = ["() => key(\"a\")", "x => key(x)", "(x, y) => key(x + y)", "(x, y, z) => key(x)"][n.min(3)];
        assert!(learn(w, f).is_err(), "{w}");
    }
    assert!(learn("open {x}", "() => key(\"a\")").unwrap_err().contains("1 gaps and the function takes 0"));
    assert!(learn("my card is 4111 1111 1111 1111", "() => key(\"a\")").unwrap_err().contains("never written"));
}

#[test]
fn a_gap_hides_nothing_the_function_uses() {
    let r = learn("write {text} beside {open}", "(a, b) => { type(a, { into: b }); say(text(\"x\")); open(\"y\"); }").unwrap();
    assert_eq!(r.gaps, ["text_", "open_"]);
    assert!(r.script.ends_with(")(text_, open_)"), "{}", r.script);
    // By their names, whatever order they stand in.
    let r = learn("send {what} towards {who}", "(who, what) => { type(who, { into: \"To\" }); type(what); }").unwrap();
    assert_eq!((r.gaps.join(" ").as_str(), r.script.ends_with(")(who, what)")), ("what who", true));
    let r = learn("wash {file name} beside {2 x}", "(a, b) => open(a + b)").unwrap();
    assert_eq!((r.gaps.join(" ").as_str(), r.script.as_str()), ("file_name _2_x", "((a, b) => open(a + b))(file_name, _2_x)"));
    assert_eq!(learn("wash {class}", "a => open(a);").unwrap().script, "(a => open(a))(class_)");
    assert_eq!(learn("wash {a}", "async (a) => { await open(a); }").unwrap().script, "await (async (a) => { await open(a); })(a)");
}
