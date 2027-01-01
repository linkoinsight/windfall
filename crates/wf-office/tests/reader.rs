//! What happens when the reader process does not do as it should. The files are made here, and the readers are programs of Windows that take
//! what they are given and never answer, or end at once.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_office::{reader_is, text_of};

fn ms(from: Instant) -> f64 { from.elapsed().as_secs_f64() * 1000.0 }

#[test]
fn one_that_does_not_answer() {
    let folder = std::env::temp_dir().join(format!("wf-office-reader-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.unheardof");
    std::fs::write(&file, (0..4000u32).map(|i| (i * 7 % 32) as u8).collect::<Vec<_>>()).unwrap();
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");

    // It looks for "--reader" in what comes in, and what comes in never ends.
    reader_is(windows.join("findstr.exe"));
    let stop = Stop::new();
    let later = stop.clone();
    let t = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); later.set(); Instant::now() });
    let r = text_of(&file, 1000, &stop);
    let back = Instant::now();
    let late = back.duration_since(t.join().unwrap()).as_secs_f64() * 1000.0;
    eprintln!("stopped: {r:?}, {late:.1} ms after the stop");
    assert!(r.is_err() && late < 60.0);

    // It ends at once.
    reader_is(windows.join("where.exe"));
    let at = Instant::now();
    let r = text_of(&file, 1000, &Stop::new());
    eprintln!("ended: {r:?} after {:.0} ms", ms(at));
    assert!(r.unwrap_err().contains("a.unheardof") && at.elapsed() < Duration::from_secs(10));

    // One that is not there.
    reader_is(folder.join("no such.exe"));
    assert!(text_of(&file, 1000, &Stop::new()).is_err());

    // The real one, asked for a file that no filter is there for, many times and from two sides at once.
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join(if cfg!(debug_assertions) { "debug" } else { "release" }).join("examples/reader.exe");
    if !real.is_file() { eprintln!("left out: {} is not built", real.display()); return; }
    reader_is(real);
    std::thread::scope(|s| for _ in 0..2 { s.spawn(|| for _ in 0..5 { let at = Instant::now(); let r = text_of(&file, 1000, &Stop::new()); eprintln!("nobody reads it: {r:?} after {:.1} ms", ms(at)); assert!(r.is_err()); }); });
    let _ = std::fs::remove_dir_all(&folder);
}
