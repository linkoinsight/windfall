//! Runs a script from a file and says how long it took: cargo run --release -p wf-lang --example run -- script.js [how often]
use std::rc::Rc;
use wf_lang::*;
struct Console;
impl Host for Console {
    fn global(&self, _: &str) -> Option<Val> { None }
    fn call(&self, _: &str, _: Args, _: &Machine) -> Result<Val, Fault> { Ok(Val::Undefined) }
    fn print(&self, text: String) { println!("{text}"); }
    fn rest(&self, ms: f64) -> Result<(), Fault> { std::thread::sleep(std::time::Duration::from_millis(ms.min(1000.0) as u64)); Ok(()) }
}
fn main() {
    let mut a = std::env::args().skip(1);
    let (Some(file), often) = (a.next(), a.next().and_then(|n| n.parse().ok()).unwrap_or(1)) else { return println!("which file?") };
    let Ok(source) = std::fs::read_to_string(&file) else { return println!("{file} cannot be read") };
    let ran = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        let mut best = f64::MAX;
        for _ in 0..often {
            let t = std::time::Instant::now();
            let m = Machine::new(Rc::new(Console), Limits::default());
            let e = m.run(&source);
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
            if let Some(f) = e.failure { println!("line {}: {}\nleft: {}", f.line, f.why, f.left); }
        }
        println!("{best:.3} ms");
    });
    if let Ok(t) = ran { let _ = t.join(); }
}
