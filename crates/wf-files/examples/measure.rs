//! What it costs, on folders made for it: cargo run --release -p wf-files --example measure -- list <folder>
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_files::*;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000.0 }
/// The middle and the slowest of so many.
fn times(name: &str, n: usize, pause: u64, mut f: impl FnMut() -> String) {
    let mut all = Vec::new();
    let mut last = String::new();
    for _ in 0..n { std::thread::sleep(Duration::from_millis(pause)); let t = Instant::now(); last = f(); all.push(ms(t)); }
    let first = all[0];
    all.sort_by(f64::total_cmp);
    println!("{name}: middle {:.2} ms, best {:.2}, slowest {:.2}, first {first:.2} ({n} times) {last}", all[n / 2], all[0], all[n - 1]);
}

fn main() {
    // Never the real one: what goes wrong is written into the log there.
    if std::env::var_os("WINDFALL_HOME").is_none() { unsafe { std::env::set_var("WINDFALL_HOME", std::env::temp_dir().join("wf-files-home")) }; }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = PathBuf::from(a.get(1).map_or(".", String::as_str));
    let stop = Stop::new();
    match a.first().map_or("", String::as_str) {
        "list" => {
            for (p, deep, most) in [("*", false, 200), ("*", false, 1_000_000), ("*9*.txt", false, 200), ("nothing*", false, 200), ("*.txt", true, 200)] {
                let p = format!("{}\\{p}", d.display());
                times(&format!("list {p} deep {deep} most {most}"), 7, 0, || format!("{} found", list(&p, deep, most, &stop).map_or(0, |v| v.len())));
            }
        }
        // A folder with many files that belongs to nobody: some of them are changed and put back.
        "watch" => {
            // Only on a computer that is there for trying.
            hold_files(std::env::var_os("WF_HOLDS").is_some());
            let undo_at = std::env::temp_dir().join(format!("wf-files-measure-{}", std::process::id()));
            let mut all = list(&format!("{}\\*", d.display()), true, 1_000_000, &stop).unwrap_or_default();
            all.retain(|e| !e.is_folder);
            println!("{} files", all.len());
            if all.len() < 100 { return; }
            let mut parts: Vec<(&str, Vec<f64>)> = Vec::new();
            for round in 0..7 {
                let (at, mut n) = (std::cell::Cell::new(Instant::now()), 0);
                let mut part = |name: &'static str| { if round == 0 { parts.push((name, Vec::new())); } parts[n].1.push(ms(at.get())); n += 1; at.set(Instant::now()); };
                let mut k = Keep::begin(&undo_at, "measured", &stop);
                k.before(std::slice::from_ref(&d));
                part("before");
                k.seen();
                k.before(std::slice::from_ref(&d));
                part("before, once more");
                let f = |i: usize| &all[all.len() / 50 * i].path;
                std::fs::write(f(1), "changed").unwrap();
                part("the first change by somebody");
                for i in 2..12 { std::fs::write(f(i), "changed").unwrap(); }
                part("ten more");
                for i in 12..22 { std::fs::remove_file(f(i)).unwrap(); }
                part("ten files gone");
                let seen = k.seen();
                part("seen");
                assert_eq!(seen.len(), 21, "{seen:?}");
                // Forty names that get in each other's way: each takes the next one's.
                let ring: Vec<(PathBuf, PathBuf)> = (0..40).map(|i| (all[i].path.clone(), all[(i + 1) % 40].path.clone())).collect();
                at.set(Instant::now());
                k.move_all(&ring, false).unwrap();
                part("forty names round");
                k.write(f(30), b"by the request").unwrap();
                part("one written");
                let kept = k.end().unwrap();
                part("end");
                let r = undo(&undo_at, &kept.id, &stop).unwrap();
                part("undo");
                let not: Vec<_> = r.iter().filter(|x| x.1.is_err()).collect();
                if !not.is_empty() || kept.is_blind || !kept.left.is_empty() { println!("round {round}: {} not put back (the first {:?}), blind {}, left {}", not.len(), not.first(), kept.is_blind, kept.left.len()); }
            }
            for (name, mut v) in parts { let first = v[0]; v.sort_by(f64::total_cmp); println!("{name}: middle {:.1} ms, slowest {:.1}, first {first:.1}", v[v.len() / 2], v[v.len() - 1]); }
            let _ = std::fs::remove_dir_all(&undo_at);
        }
        // What keeping costs each kind of act, on small folders of its own.
        "acts" => {
            let undo_at = std::env::temp_dir().join(format!("wf-files-measure-{}", std::process::id()));
            let own = d.join(format!("wf-files-acts-{}", std::process::id()));
            let mut parts: Vec<(&'static str, Vec<f64>)> = Vec::new();
            let mut note = |name: &'static str, ms: f64| match parts.iter_mut().find(|p| p.0 == name) { Some(p) => p.1.push(ms), None => parts.push((name, vec![ms])) };
            for round in 0..a.get(2).and_then(|n| n.parse().ok()).unwrap_or(25) {
                let w = own.join(round.to_string());
                let f = |n: &str, i: usize| w.join(format!("{n}{i}.txt"));
                std::fs::create_dir_all(w.join("to")).unwrap();
                for i in 0..200 { std::fs::write(f("a", i), format!("text {i}")).unwrap(); }
                std::fs::write(w.join("one.bin"), vec![b'x'; 1 << 20]).unwrap();
                std::thread::sleep(Duration::from_millis(150));
                let mut go = |name: &'static str, end: &'static str, f: &mut dyn FnMut(&mut Keep)| {
                    let mut k = Keep::begin(&undo_at, "measured", &stop);
                    let t = Instant::now();
                    f(&mut k);
                    note(name, ms(t));
                    let t = Instant::now();
                    let id = k.end().map(|k| k.id);
                    note(end, ms(t));
                    if let Some(id) = id { let t = Instant::now(); let r = undo(&undo_at, &id, &stop).unwrap(); if end.ends_with("hundred") { note("undo of a hundred written", ms(t)); } assert!(r.iter().all(|r| r.1.is_ok()), "{name}: {r:?}"); }
                };
                go("a request with no change", "  its end", &mut |_| {});
                go("write over a small file", "  its end after a small one", &mut |k| k.write(&f("a", 0), b"by the request").unwrap());
                go("write a new small file", "  its end after a new one", &mut |k| k.write(&f("new", 0), b"by the request").unwrap());
                go("write over 1 MB", "  its end after 1 MB", &mut |k| k.write(&w.join("one.bin"), &vec![b'y'; 1 << 20]).unwrap());
                go("copy 1 MB", "  its end after a copy", &mut |k| { k.copy(&w.join("one.bin"), &w.join("two.bin"), false).unwrap(); });
                let pairs: Vec<(PathBuf, PathBuf)> = (0..100).map(|i| (f("a", i), w.join("to"))).collect();
                let large = |n: &str| std::fs::write(w.join(n), vec![b'z'; 60 << 20]).unwrap();
                if round < 5 { go("a command that makes 60 MB", "  its end after 60 MB", &mut |k| { k.before(std::slice::from_ref(&w)); large("large"); k.seen(); }); }
                go("move 100 files", "  its end after moving", &mut |k| k.move_all(&pairs, false).unwrap());
                go("a command that names nothing", "  its end after nothing", &mut |k| { k.before(std::slice::from_ref(&w)); k.seen(); });
                let by = |n: &str, t: &str| std::fs::write(w.join(n), t).unwrap();
                go("a command that names 1 MB and writes in it", "  its end after 1 MB of a command", &mut |k| { k.before(&[w.join("one.bin"), w.clone()]); by("one.bin", "other"); k.seen(); });
                go("a command that makes ten and changes ten", "  its end after twenty", &mut |k| { k.before(std::slice::from_ref(&w)); for i in 0..10 { by(&format!("n{i}"), "new"); by(&format!("a{i}.txt"), "other"); } k.seen(); });
                go("a command that makes a hundred", "  its end after a hundred", &mut |k| { k.before(std::slice::from_ref(&w)); for i in 0..100 { by(&format!("n{i}"), "new"); } k.seen(); });
                std::fs::write(w.join("one.bin"), vec![b'x'; 1 << 20]).unwrap();
                { let mut k = Keep::begin(&undo_at, "measured", &stop); k.before(&[w.join("one.bin"), w.clone()]); for (name, p) in [("asked whether it stands for 1 MB", w.join("one.bin")), ("asked whether it stands for a folder of 200", w.clone())] { let t = Instant::now(); let r = k.not_kept(&[p]); note(name, ms(t)); assert!(r.is_empty(), "{r:?}"); } k.look_away(); }
            }
            for i in 0..100 { let mut k = Keep::begin(&undo_at, "measured", &stop); for j in 0..10 { k.write(&own.join(format!("{i}")).join(format!("{j}.txt")), b"one of ten").unwrap(); } k.end(); }
            for _ in 0..20 { let t = Instant::now(); let n = kept(&undo_at).len(); let took = ms(t); assert!((100..110).contains(&n), "{n}"); match parts.iter_mut().find(|p| p.0 == "a hundred requests listed") { Some(p) => p.1.push(took), None => parts.push(("a hundred requests listed", vec![took])) } }
            for (name, mut v) in parts { v.sort_by(f64::total_cmp); println!("{name:46} middle {:7.2} ms  best {:7.2}  slowest {:7.2}", v[v.len() / 2], v[0], v[v.len() - 1]); }
            for p in [&undo_at, &own] { let _ = std::fs::remove_dir_all(p); }
        }
        // Each line of a file is a command. With "times" each is done so many times, without showing what it says.
        "run" => {
            let n = a.get(2).and_then(|n| n.parse().ok()).unwrap_or(1);
            let t = Instant::now();
            get_ready();
            let c = Command { line: "'hello'", folder: None, quiet: Duration::from_secs(60), most: Duration::from_secs(300), input: None };
            let r = run(&c, &stop, &mut |_| {});
            println!("start and the first command: {:.0} ms {r:?}", ms(t));
            for line in std::fs::read_to_string(&d).unwrap_or_default().lines().filter(|l| !l.trim().is_empty()) {
                let line = line.replace("\\n", "\n");
                let c = Command { line: &line, ..c };
                if n > 1 { times(&line, n, a.get(3).and_then(|p| p.parse().ok()).unwrap_or(0), || run(&c, &stop, &mut |_| {}).map_or_else(|e| e, |r| r.code.to_string())); continue; }
                let (t, mut first) = (Instant::now(), None);
                let r = run(&c, &stop, &mut |_| { first.get_or_insert_with(|| ms(t)); });
                let all = ms(t);
                match r { Ok(r) => println!("> {line}\n{}  [{} late {} shows {} · {all:.1} ms, first {:.1}]", r.out, r.code, r.late, r.shows, first.unwrap_or(0.0)), Err(e) => println!("> {line}\n  [error {e} · {all:.1} ms]") }
            }
        }
        _ => println!("measure list <folder> | watch <folder> | acts <folder> [rounds] | run <file> [times] [pause in ms]"),
    }
}
