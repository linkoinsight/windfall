//! For trying: the reader process on its own (`--reader`), and what is in a file: `reader text <file> [letters]`, `reader table <file> [sheet]`.
use std::path::Path;
use std::time::Instant;
use wf_base::json::Json;
use wf_base::stop::Stop;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let (stop, at) = (Stop::new(), Instant::now());
    let r = match a[..] {
        ["--reader"] => std::process::exit(wf_office::reader_main()),
        ["text", f] => wf_office::text_of(Path::new(f), 100_000, &stop),
        ["text", f, most] => wf_office::text_of(Path::new(f), most.parse().unwrap_or(100_000), &stop),
        ["table", f] | ["table", f, _] => wf_office::table_of(Path::new(f), a.get(2).copied(), &stop).map(|(names, rows)| format!("{names:?}\n{}", rows.into_iter().map(|r| Json::List(r).to_string() + "\n").collect::<String>())),
        ["wmi", q] => { for _ in 0..3 { let at = Instant::now(); let r = wf_office::wmi(q, &stop); eprintln!("{:.1} ms, {:?}", at.elapsed().as_secs_f64() * 1000.0, r.map(|r| r.len())); } wf_office::wmi(q, &stop).map(|r| r.iter().map(|o| o.to_string() + "\n").collect()) }
        ["find", w] | ["find", w, _] => { for _ in 0..3 { let at = Instant::now(); let r = wf_office::search(w, a.get(2).map(Path::new), 20, &stop); eprintln!("{:.1} ms, {:?}", at.elapsed().as_secs_f64() * 1000.0, r.map(|r| r.len())); } wf_office::search(w, a.get(2).map(Path::new), 20, &stop).map(|r| format!("{} found", r.len())) }
        _ => Err("reader text <file> [letters] | table <file> [sheet]".into()),
    };
    let took = at.elapsed();
    match r { Ok(t) => println!("{t}"), Err(e) => println!("No: {e}") }
    eprintln!("{:.1} ms", took.as_secs_f64() * 1000.0);
}
