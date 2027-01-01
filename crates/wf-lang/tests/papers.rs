//! The programs that models wrote in the research, run here against a make-believe Windows and compared with what they do in Node.
//! Those of them that were Python are not here.
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::rc::Rc;
use wf_base::json::Json;
use wf_lang::*;

struct Pipe { to: RefCell<ChildStdin>, from: RefCell<BufReader<ChildStdout>>, stopped: Cell<bool> }
impl Pipe { fn ask(&self, q: Json) -> Json { writeln!(self.to.borrow_mut(), "{q}").unwrap(); let mut s = String::new(); self.from.borrow_mut().read_line(&mut s).unwrap(); Json::parse(&s).unwrap() } }

#[derive(Clone)]
struct World(Rc<Pipe>);
struct Thing { world: World, id: i64 }
impl World {
    fn give(&self, v: &Val) -> Json {
        match v {
            Val::Object(o) => o.as_any().downcast_ref::<Thing>().map_or(Json::Null, |t| Json::map().with("$h", t.id)),
            Val::List(l) => Json::List(l.borrow().iter().map(|v| self.give(v)).collect()), Val::Map(m) => m.borrow().iter().fold(Json::map(), |j, (k, v)| j.with(k, self.give(v))),
            v => v.to_json().unwrap_or(Json::Null),
        }
    }
    fn take(&self, j: &Json) -> Val {
        match j { Json::Map(m) if j.has("$h") => { let _ = m; Val::Object(Rc::new(Thing { world: self.clone(), id: j.get("$h").int().unwrap() })) } Json::List(l) => Val::list(l.iter().map(|j| self.take(j)).collect()), j => Val::from_json(j) }
    }
    fn ask(&self, q: Json, a: &[Val]) -> Result<Val, Fault> {
        let r = self.0.ask(q.with("a", Json::List(a.iter().map(|v| self.give(v)).collect())));
        if let Some(why) = r.get("fault").str() { self.0.stopped.set(r.get("stop").is_true()); return Err(Fault::new(why)); }
        Ok(self.take(r.get("v")))
    }
}
impl Object for Thing {
    fn name(&self) -> String { "[object]".into() }
    fn get(&self, k: &str) -> Result<Val, Fault> { self.world.ask(Json::map().with("op", "get").with("h", self.id).with("n", k), &[]) }
    fn set(&self, k: &str, v: Val) -> Result<(), Fault> { self.world.ask(Json::map().with("op", "set").with("h", self.id).with("n", k), &[v]).map(|_| ()) }
    fn call(&self, m: &str, a: Args, _: &Machine) -> Result<Val, Fault> { self.world.ask(Json::map().with("op", "call").with("h", self.id).with("n", m), &a.all) }
    fn as_any(&self) -> &dyn std::any::Any { self }
}
const HAS: [&str; 16] = ["open", "click", "set", "fill", "keys", "see", "wait", "read", "all", "files", "rename", "com", "check", "ask", "look", "say"];
impl Host for World {
    fn global(&self, n: &str) -> Option<Val> { HAS.contains(&n).then(|| Val::Native(n.into())) }
    fn names(&self) -> Vec<&str> { HAS.to_vec() }
    fn call(&self, n: &str, a: Args, _: &Machine) -> Result<Val, Fault> { self.ask(Json::map().with("f", n), &a.all) }
    fn print(&self, _: String) {}
    fn rest(&self, _: f64) -> Result<(), Fault> { Ok(()) }
}

#[test]
fn what_models_wrote_does_the_same_as_in_node() {
    let Ok(mut node) = Command::new("node").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/node/papers.mjs")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() else { println!("no Node here: nothing compared"); return };
    let (to, from) = (node.stdin.take().unwrap(), BufReader::new(node.stdout.take().unwrap()));
    let (bad, n, ok) = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        let world = World(Rc::new(Pipe { to: to.into(), from: from.into(), stopped: Cell::new(false) }));
        let (mut bad, mut n, mut ok) = (Vec::new(), 0, 0);
        loop {
            let p = world.0.ask(Json::map().with("begin", n as i64));
            if p.is_null() { break; }
            // Every second one comes in pieces, as it does from a model.
            let m = Machine::new(Rc::new(world.clone()), Limits::default());
            world.0.stopped.set(false);
            let mut left = p.get("src").text().chars().collect::<Vec<_>>().into_iter();
            let e = if n % 2 == 0 { m.run(p.get("src").text()) } else { m.run_while(&mut || { let s: String = left.by_ref().take(5).collect(); Ok((!s.is_empty()).then_some(s)) }) };
            let r = world.0.ask(Json::map().with("end", e.failure.as_ref().map_or("done", |f| &f.why)).with("stop", world.0.stopped.get()));
            let (here, there) = (r.get("here"), r.get("node"));
            if ["log", "said", "ok"].iter().any(|k| here.get(k) != there.get(k)) { bad.push(format!("---- {}\n{}\n  here {here}\n  {:?}\n  Node {there}", p.get("name").text(), p.get("src").text(), e.failure)); }
            ok += here.get("ok").is_true() as usize;
            n += 1;
        }
        (bad, n, ok)
    }).unwrap().join().unwrap();
    let _ = node.wait();
    println!("{n} runs of what models wrote, {} differ from Node, {ok} did what was asked", bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
