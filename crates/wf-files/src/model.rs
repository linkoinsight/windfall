//! Several requests, somebody at work between them, and all of it undone in any order while something goes wrong. It is held against a model that knows
//! nothing of notes, numbers and copies: only what there was before and after each request.
use crate::trials::{Dice, Work, number, some_of};
use crate::{Changed, Keep, Why, disk, kept, undo};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;

type State = BTreeMap<String, String>;
type Told = Vec<(Changed, Result<(), Why>)>;
struct Request { id: String, before: State, after: State }

/// Capitals do not count.
fn state(w: &Work) -> State { w.state().into_iter().map(|(k, v)| (k.to_lowercase(), v)).collect() }
/// No two are ever the same, but many are of one length.
fn text(who: &str, n: &mut usize, d: &mut Dice) -> String { *n += 1; format!("{who} {n:05}{}", "x".repeat(d.next(3))) }
fn by_request(k: &mut Keep, w: &Work, d: &mut Dice, n: &mut usize) {
    let (a, b, what) = (some_of(w, d), some_of(w, d), d.next(9));
    let r = match what {
        0..=2 => { let t = text("request", n, d); k.write(&a, t.as_bytes()) }
        3 | 4 => k.move_to(&a, &b, d.next(2) == 0).map(|_| ()),
        5 => k.copy(&a, &b, d.next(2) == 0).map(|_| ()),
        6 => k.remove(&a),
        7 => k.folder(&a),
        _ => { let (c, e) = (some_of(w, d), some_of(w, d)); k.move_all(&[(a.clone(), b.clone()), (c, e)], d.next(2) == 0) }
    };
    if std::env::var_os("WF_SHOW").is_some() { eprintln!("own {what} {} {} {r:?}", a.display(), b.display()); }
}
/// The person, or a command. In the test's own folder only.
fn by_hand(who: &str, w: &Work, d: &mut Dice, n: &mut usize) {
    let (a, b, what) = (some_of(w, d), some_of(w, d), d.next(8));
    if (3..=5).contains(&what) && disk::is_other(&a) != disk::is_other(&b) { return; }
    let r = match what { 0..=2 => std::fs::write(&a, text(who, n, d)), 3 | 4 => std::fs::rename(&a, &b), 5 => std::fs::copy(&a, &b).map(|_| ()), 6 => if a.is_dir() { std::fs::remove_dir_all(&a) } else { std::fs::remove_file(&a) }, _ => std::fs::create_dir_all(&a) };
    if std::env::var_os("WF_SHOW").is_some() { eprintln!("{who} {what} {} {} {r:?}", a.display(), b.display()); }
}

/// What lies with the copies as one of many in one file.
/// And what lies in the recycle bin, where it was put.
fn in_the_bin(noted: &str) -> Vec<String> {
    fn all(p: &Path, out: &mut Vec<String>) { if p.is_dir() { for e in std::fs::read_dir(p).into_iter().flatten().flatten() { all(&e.path(), out); } } else if let Ok(b) = std::fs::read(p) { out.push(String::from_utf8_lossy(&b).into_owned()); } }
    let mut out = Vec::new();
    for l in noted.lines() { if let Some(at) = l.find("C:\\$Recycle.Bin") { let t = &l[at..]; let end = t.find("$R").and_then(|r| t.get(r + 8..)?.find(char::is_whitespace).map(|e| r + 8 + e)).unwrap_or(t.len()); all(Path::new(&t[..end]), &mut out); } }
    out
}
fn packed(w: &Work) -> String { std::fs::read_dir(&w.undo).into_iter().flatten().flatten().flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten()).filter(|f| f.file_name().to_string_lossy().starts_with("pack")).map(|f| String::from_utf8_lossy(&std::fs::read(f.path()).unwrap_or_default()).into_owned()).collect() }
/// What must hold whatever went wrong. `is_broken`: a copy was taken away, so something may be lost, but never without a word.
fn wrong(w: &Work, j: &Request, prior: &State, now: &State, (told, noted): (&Told, &str), is_broken: bool) -> Option<String> {
    let name = |p: &Path| p.strip_prefix(w.path("")).map(|p| p.to_string_lossy().to_lowercase()).or_else(|_| p.strip_prefix(w.path("@")).map(|p| format!("@{}", p.to_string_lossy().to_lowercase()))).unwrap_or_default();
    let failed: Vec<String> = told.iter().filter(|t| t.1.is_err()).flat_map(|(c, _)| match c { Changed::New(a) | Changed::Other(a) | Changed::Gone(a) => vec![name(a)], Changed::Moved(a, b) => vec![name(a), name(b)], _ => Vec::new() }).collect();
    let is_in = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with('\\'));
    let is_told = |k: &str| failed.iter().any(|f| is_in(k, f) || is_in(f, k));
    for (k, v) in prior {
        let (before, after) = (j.before.get(k), j.after.get(k));
        if after == Some(v) && before != after || now.get(k) == Some(v) { continue; }
        // A folder looks like the one that was there before it.
        if v == "folder" && is_told(k) { continue; }
        if before == after && after == Some(v) { return Some(format!("{k} was not touched by the request, and is now {:?}", now.get(k))); }
        if v != "folder" && !now.values().any(|x| x == v) { return Some(format!("{k} was somebody's later work and is lost: {v}")); }
    }
    for k in j.before.keys().chain(j.after.keys()) {
        let (before, after, is) = (j.before.get(k), j.after.get(k), now.get(k));
        if before == after || is == before || is_told(k) { continue; }
        // Moved back with what somebody has written in it since.
        if is.is_some_and(|v| v != "folder" && prior.values().any(|x| x == v)) { continue; }
        // On a stick a folder in which the request did more is not known again. That is told by the name it had on the way, and the file is where it was.
        if !failed.is_empty() && disk::is_fat(&w.path("@x")) && before.is_some_and(|b| b != "folder" && prior.values().any(|x| x == b) && now.values().any(|x| x == b)) { continue; }
        // The request had moved it, and there somebody has taken it away before the undoing. (Folders all look the same, so they are counted.)
        let folders = |s: &State| s.values().filter(|v| *v == "folder").count();
        if let (Some(b), None) = (before, is) && if b == "folder" { folders(prior) < folders(&j.after) } else { j.after.values().any(|x| x == b) && !prior.values().any(|x| x == b) } { continue; }
        return Some(format!("{k} is said to be undone: it was {before:?}, was left as {after:?}, stood there as {:?} and is {is:?}", prior.get(k)));
    }
    if let Some(k) = now.keys().find(|k| k.contains('~')) { return Some(format!("{k} stays lying there")); }
    if !is_broken { let (all, packs) = (w.state_of(&w.d.0), packed(w) + &in_the_bin(noted).join("\n")); if let Some((k, v)) = j.before.iter().find(|(_, v)| *v != "folder" && !all.values().any(|x| x == *v) && !v.split_once(' ').is_some_and(|v| packs.contains(v.1)) && j.after.values().all(|x| x != *v)) { return Some(format!("what was in {k} is nowhere any more: {v}")); } }
    None
}

fn in_any_order(name: &str, is_watched: bool) {
    let first = number("WF_FIRST", 1);
    let until = Instant::now() + Duration::from_secs(number("WF_SECONDS", 3600));
    let (mut undone, mut whole) = (0, 0);
    for seed in first..first + number("WF_RUNS", 40) {
        if Instant::now() > until { println!("up to {seed}"); break; }
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        if std::env::var_os("WF_SHOW").is_some() { eprintln!("seed {seed}"); }
        let (w, mut n) = (Work::new(name), 0);
        if d.next(3) == 0 || name.starts_with("fat") { std::fs::create_dir(w.path("@")).unwrap(); }
        for _ in 0..8 { let p = some_of(&w, &mut d); let _ = std::fs::create_dir_all(p.parent().unwrap()); let _ = std::fs::write(&p, text("before", &mut n, &mut d)); }
        let (has_person, mut all) = (d.next(3) > 0, Vec::new());
        for _ in 0..1 + d.next(4) {
            std::thread::sleep(Duration::from_millis(17));
            let before = state(&w);
            let mut k = w.keep();
            for _ in 0..1 + d.next(3) {
                if !is_watched || d.next(2) == 0 { for _ in 0..1 + d.next(3) { by_request(&mut k, &w, &mut d, &mut n); } continue; }
                k.before(&if w.path("@").is_dir() { vec![w.path(""), w.path("@")] } else { vec![w.path("")] });
                for _ in 0..1 + d.next(5) { by_hand("command", &w, &mut d, &mut n); }
                k.seen();
            }
            let Some(r) = k.end() else { assert!(before == state(&w), "{seed}: nothing kept, and yet {}", crate::trials::differ(&before, &state(&w))); continue };
            assert!(r.left.is_empty() && !r.is_blind, "{seed}: {r:?}");
            all.push(Request { id: r.id, before, after: state(&w) });
            std::thread::sleep(Duration::from_millis(17));
            if has_person { for _ in 0..d.next(4) { by_hand("person", &w, &mut d, &mut n); } }
        }
        let mut is_whole = true;
        let (start, is_plain) = (all.first().map(|j| j.before.clone()), !has_person && d.next(2) == 0);
        while !all.is_empty() {
            let j = all.remove(if is_plain { all.len() - 1 } else { d.next(all.len()) });
            let (place, prior, noted) = (w.undo.join(&j.id), state(&w), w.noted(&j.id));
            let how = if is_plain { 0 } else { d.next(6) };
            let mut is_broken = false;
            match how {
                // A copy is missing.
                1 => { let copies: Vec<_> = std::fs::read_dir(&place).unwrap().flatten().filter(|e| e.file_name() != "undo.json").collect(); if !copies.is_empty() { is_broken = true; disk::delete_all(&copies[d.next(copies.len())].path()).unwrap(); } }
                // Ended in the middle of it: what had come of it was not written down.
                2 | 3 => {
                    let text = std::fs::read(place.join("undo.json")).unwrap();
                    let (stop, held) = (Stop::new(), prior.iter().filter(|(_, v)| *v != "folder").nth(d.next(prior.len())).map(|(k, _)| w.path(k)).filter(|_| how == 2).and_then(|p| { use std::os::windows::fs::OpenOptionsExt; std::fs::OpenOptions::new().read(true).share_mode(0).open(p).ok() }));
                    let t = (how == 3).then(|| { let (stop, us) = (stop.clone(), d.next(9000) as u64); std::thread::spawn(move || { std::thread::sleep(Duration::from_micros(us)); stop.set(); }) });
                    let r = undo(&w.undo, &j.id, &stop).unwrap();
                    if let Some(t) = t { t.join().unwrap(); }
                    drop(held);
                    if let Some(e) = wrong(&w, &j, &prior, &state(&w), (&r, &noted), false) { panic!("{seed} {how}, the first time: {e}\n{noted}\n{}", w.short(&r)); }
                    std::fs::write(place.join("undo.json"), text).unwrap();
                }
                _ => {}
            }
            let r = undo(&w.undo, &j.id, &Stop::new()).unwrap();
            undone += 1;
            whole += r.iter().all(|r| r.1.is_ok()) as usize;
            is_whole &= r.iter().all(|r| r.1.is_ok());
            // From one disk to another they are copied, and what comes back so in one undoing is not always known again in the next: that is told.
            assert!(is_whole || !is_plain || w.path("@").is_dir(), "{seed}: {}\n{noted}", w.short(&r));
            if let Some(e) = wrong(&w, &j, &prior, &state(&w), (&r, &noted), is_broken) { panic!("{seed} {how}: {e}\n{noted}\n{}\nbefore {:#?}\nafter {:#?}\nprior {prior:#?}\nnow {:#?}", w.short(&r), j.before, j.after, state(&w)); }
        }
        if is_plain && is_whole && let Some(s) = start { assert!(s == state(&w), "{seed}: {}", crate::trials::differ(&s, &state(&w))); assert!(kept(&w.undo).is_empty()); }
    }
    println!("{undone} undone, {whole} of them whole");
}
#[test]
fn several_requests_in_any_order() { in_any_order("order", false); }
#[test]
fn several_requests_on_an_old_stick() { in_any_order("fat", false); }
#[test]
#[ignore = "holds files, for a test PC, where it has not been to its end yet"]
fn several_requests_with_commands_in_any_order() { in_any_order("orders", true); }
/// A stick with FAT, where a file gets another number when it is moved or called otherwise: what was done there by the request goes back all the same,
/// and what somebody has put there since is not taken for it.
#[test]
fn on_a_stick_where_numbers_are_places() {
    let w = Work::new("fat-one");
    let on = |n: &str| w.path(&format!("@{n}"));
    for (n, t) in [("a.txt", "one"), ("b.txt", "two"), ("folder/c.txt", "three"), ("folder/deep/d.txt", "four"), ("1", "1"), ("2", "2")] { std::fs::create_dir_all(on(n).parent().unwrap()).unwrap(); std::fs::write(on(n), t).unwrap(); }
    let was = w.state();
    let mut k = w.keep();
    k.write(&on("new.txt"), b"new").unwrap();
    k.write(&on("a.txt"), b"one more").unwrap();
    k.move_to(&on("b.txt"), &on("folder/deep/b by a much longer name than before.txt"), false).unwrap();
    k.move_to(&on("folder"), &on("folder 2"), false).unwrap();
    k.copy(&on("folder 2"), &on("folder 3"), false).unwrap();
    k.move_to(&on("a.txt"), &w.path("a.txt"), false).unwrap();
    k.move_all(&[(on("1"), on("2")), (on("2"), on("1"))], false).unwrap();
    k.end().unwrap();
    let r = w.undo_last();
    assert!(r.iter().all(|r| r.1.is_ok()) && w.state() == was, "{}\n{}", w.short(&r), crate::trials::differ(&was, &w.state()));
    // Moved, taken away by the person, and then something else has its name in both places.
    let mut k = w.keep();
    k.move_to(&on("b.txt"), &on("folder/b.txt"), false).unwrap();
    let id = k.end().unwrap().id;
    std::fs::remove_file(on("folder/b.txt")).unwrap();
    for how in 0..2 {
        std::fs::write(on(["b.txt", "folder/b.txt"][how]), "by the person").unwrap();
        let now = w.state();
        let r = undo(&w.undo, &id, &Stop::new()).unwrap();
        assert!(r.len() == 1 && r[0].1.is_err() && w.state() == now, "{how}: {}", w.short(&r));
        std::fs::remove_file(on(["b.txt", "folder/b.txt"][how])).unwrap();
    }
}
/// Thrown away from such a stick, the copy is gone as well, and somebody has made another folder of that name: it is not said to be back.
#[test]
fn another_folder_in_its_place_on_a_stick() {
    let w = Work::new("fat-two");
    std::fs::create_dir_all(w.path("@folder/deep")).unwrap();
    let mut k = w.keep();
    k.remove(&w.path("@folder")).unwrap();
    let id = k.end().unwrap().id;
    for e in std::fs::read_dir(w.undo.join(&id)).unwrap().flatten().filter(|e| e.file_name() != "undo.json") { disk::delete_all(&e.path()).unwrap(); }
    std::thread::sleep(Duration::from_millis(20));
    std::fs::create_dir(w.path("@folder")).unwrap();
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(r.len() == 1 && r[0].1.is_err(), "{}", w.short(&r));
}
/// Two requests, one undone after the other, on a disk where what comes back is a copy: the first still knows its own.
#[test]
fn undone_one_after_the_other_on_another_disk() {
    let w = Work::new("after another");
    std::fs::create_dir(w.path("@")).unwrap();
    let (p, was) = (w.path("@a.txt"), w.state());
    for t in ["first", "second"] { let mut k = w.keep(); k.write(&p, t.as_bytes()).unwrap(); k.end().unwrap(); std::thread::sleep(Duration::from_millis(5)); }
    for _ in 0..2 { let r = w.undo_last(); assert!(r.iter().all(|r| r.1.is_ok()), "{}", w.short(&r)); }
    assert_eq!(was, w.state());
}

/// The program ended, and of the notes the last lines never came to the disk: all that was not asked for to be there before it went on may be missing,
/// also half a line. What there was is there all the same, in its place or with the copies, and nothing of somebody else's is touched.
#[test]
fn notes_that_end_in_the_middle() {
    let first = number("WF_FIRST", 1);
    let until = Instant::now() + Duration::from_secs(number("WF_SECONDS", 3600));
    for seed in first..first + number("WF_RUNS", 60) {
        if Instant::now() > until { println!("up to {seed}"); break; }
        if std::env::var_os("WF_SHOW").is_some() { eprintln!("seed {seed}"); }
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (w, mut n) = (Work::new("cut"), 0);
        if d.next(3) == 0 { std::fs::create_dir(w.path("@")).unwrap(); }
        for _ in 0..10 { let p = some_of(&w, &mut d); let _ = std::fs::create_dir_all(p.parent().unwrap()); let _ = std::fs::write(&p, text("before", &mut n, &mut d)); }
        let before = state(&w);
        let mut k = w.keep();
        for _ in 0..1 + d.next(6) { by_request(&mut k, &w, &mut d, &mut n); }
        let place = w.undo.join(k.id());
        let Ok(all) = std::fs::read(place.join("notes.jsonl")) else { continue };
        // From here on nobody has waited for them to be on the disk.
        let safe = crate::notes::LASTING.with(|l| l.get()).min(all.len());
        let id = k.broken_off();
        let cut = safe + d.next(all.len() - safe + 1);
        std::fs::write(place.join("notes.jsonl"), &all[..cut]).unwrap();
        std::thread::sleep(Duration::from_millis(17));
        // The person has gone on.
        if d.next(2) == 0 { by_hand("person", &w, &mut d, &mut n); }
        let (prior, prior_all) = (state(&w), w.state_of(&w.d.0));
        let told = kept(&w.undo);
        let r = if told.is_empty() { Vec::new() } else { undo(&w.undo, &id, &Stop::new()).unwrap() };
        let (now, all_there) = (state(&w), w.state_of(&w.d.0));
        let is_there = |v: &String| v == "folder" || all_there.values().any(|x| x == v);
        let about = || format!("{} of {} bytes, {safe} safe\n{}\nbefore {before:#?}\nprior {prior:#?}\nnow {now:#?}\n{}", cut, all.len(), w.short(&r), String::from_utf8_lossy(&all));
        // What the request itself had written may go, and nothing else, wherever it lay.
        if let Some((k, v)) = prior_all.iter().find(|(_, v)| (v.contains(" before ") || v.contains(" person ")) && !is_there(v)) { panic!("{seed}: {k} is lost: {v}\n{}", about()); }
    }
}
/// On another disk it was written to and then moved, and the computer went down before the last lines were on the disk: nobody knows of the move, and
/// what was in it before is in the copy and nowhere else.
#[test]
fn a_copy_stays_when_its_file_is_not_where_it_was() {
    let w = Work::new("cut-one");
    std::fs::create_dir_all(w.path("@folder")).unwrap();
    std::fs::write(w.path("@a.txt"), "before").unwrap();
    let mut k = w.keep();
    k.write(&w.path("@a.txt"), b"by the request").unwrap();
    k.move_to(&w.path("@a.txt"), &w.path("@folder/b.txt"), false).unwrap();
    let place = w.undo.join(k.id());
    let id = k.broken_off();
    let all = std::fs::read(place.join("notes.jsonl")).unwrap();
    std::fs::write(place.join("notes.jsonl"), &all[..crate::notes::LASTING.with(|l| l.get())]).unwrap();
    assert_eq!(kept(&w.undo).len(), 1);
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    assert!(std::fs::read(w.path("@a.txt")).is_ok_and(|b| b == b"before"), "{}\n{}", w.short(&r), String::from_utf8_lossy(&all));
}
#[test]
fn a_hundred_and_fifty_and_the_first_of_them() {
    let w = Work::new("150");
    let p = w.file("a.txt", "at first");
    let was = state(&w);
    let mut ids = Vec::new();
    for i in 0..150 { let mut k = w.keep(); k.write(&p, format!("request {i}").as_bytes()).unwrap(); if i == 0 { k.write(&w.path("only the first"), b"x").unwrap(); } ids.push(k.end().unwrap().id); }
    crate::tidy_but(&w.undo, &ids[..1]);
    // The first is somebody's. It takes back what is still as it left it, says that the other is not, and lays what was there beside it.
    let r = undo(&w.undo, &ids[0], &Stop::new()).unwrap();
    assert!(r.len() == 2 && r.iter().any(|(c, r)| *c == Changed::New(w.path("only the first")) && r.is_ok()) && r.iter().any(|(c, r)| *c == Changed::Other(p.clone()) && *r == Err(Why::Beside(w.path("a (earlier).txt")))), "{}", w.short(&r));
    assert_eq!((std::fs::read(&p).unwrap(), std::fs::read(w.path("a (earlier).txt")).unwrap()), (b"request 149".to_vec(), b"at first".to_vec()));
    std::fs::remove_file(w.path("a (earlier).txt")).unwrap();
    // One that has been tidied away is not said to be undone, and nothing is touched for it.
    assert!(undo(&w.undo, &ids[20], &Stop::new()).unwrap_err().contains("nothing is kept") && std::fs::read(&p).unwrap() == b"request 149");
    // All that are left, the last one first: then it is as the first of those found it.
    for id in ids[50..].iter().rev() { let r = undo(&w.undo, id, &Stop::new()).unwrap(); assert!(r.iter().all(|r| r.1.is_ok()), "{}", w.short(&r)); }
    assert_eq!(std::fs::read(&p).unwrap(), b"request 49");
    assert_eq!(was.len(), state(&w).len());
}
/// There was no room for it in the bin, or there is none: then what was thrown away lies with the copies, and goes when its days are over and not
/// sooner because it is large.
#[test]
fn what_was_thrown_away_stays_its_days_however_large() {
    let w = Work::new("thrown");
    let mut ids = Vec::new();
    for n in ["one", "two", "three"] {
        let p = w.file(n, n);
        // It takes no room: only its length says that it is large.
        assert!(std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&p).output().unwrap().status.success());
        std::fs::File::options().write(true).open(&p).unwrap().set_len(3 << 30).unwrap();
        let mut k = w.keep();
        k.remove(&p).unwrap();
        ids.push(k.end().unwrap().id);
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut k = w.keep();
    k.write(&w.path("small"), b"x").unwrap();
    k.end().unwrap();
    crate::tidy(&w.undo);
    assert_eq!(kept(&w.undo).len(), 4);
    w.older(&ids[0], 4.0);
    crate::tidy(&w.undo);
    assert!(undo(&w.undo, &ids[0], &Stop::new()).is_err());
    let r = undo(&w.undo, &ids[1], &Stop::new()).unwrap();
    assert!(r.iter().all(|r| r.1.is_ok()) && std::fs::metadata(w.path("two")).unwrap().len() == 3 << 30, "{}", w.short(&r));
}
/// It is being undone, and just then its days are over: what that still needs does not go under it.
#[test]
fn nothing_is_tidied_while_it_is_undone() {
    let w = Work::new("tidied");
    let p = w.file("a.txt", "one");
    let mut k = w.keep();
    k.write(&p, b"two").unwrap();
    let id = k.end().unwrap().id;
    w.older(&id, 4.0);
    let files = |id: &str| std::fs::read_dir(w.undo.join(id)).map(|d| d.count()).unwrap_or(0);
    let held = crate::notes::hold_for_undo(&w.undo.join(&id)).unwrap();
    std::fs::write(w.undo.join(&id).join("undone-1"), "what the request had made").unwrap();
    let n = files(&id);
    crate::tidy(&w.undo);
    assert_eq!(files(&id), n);
    crate::notes::let_go(&w.undo.join(&id), held);
    crate::tidy(&w.undo);
    assert_eq!(files(&id), 0);
}
/// It has been changed since, and what was there before cannot be laid beside it, for the name would be too long, or it is only the copy among many of
/// a command. Whoever is told that it was left as it is gets to know where the other one lies.
#[test]
fn the_earlier_one_is_always_to_be_found() {
    let w = Work::new("found");
    for name in ["short.txt".to_string(), format!("{}.txt", "n".repeat(251))] {
        let p = w.file(&name, "by the command");
        let (f, id) = (disk::at(&p).unwrap().unwrap(), "0123456789abcdef0123456789abcdef");
        let place = w.undo.join(id);
        std::fs::create_dir(&place).unwrap();
        std::fs::write(place.join("pack0"), "xxxat firstxxx").unwrap();
        let mut n = crate::notes::Note::new(crate::notes::Kind::Contents, &p, &p, 1).left_as(&f);
        (n.kept, n.is_sure, n.was) = (Some(place.join("pack0#3+8")), true, Some(crate::notes::Was { key: f.key, size: 8, written: f.written - 1 }));
        crate::notes::Record { title: "a trial".into(), at: wf_base::time::now(), place: place.clone(), notes: vec![n], ..Default::default() }.write().unwrap();
        std::fs::write(&p, "by the person, later").unwrap();
        let r = undo(&w.undo, id, &Stop::new()).unwrap();
        let lies = match &r[..] { [(_, Err(Why::Beside(p) | Why::Newer(Some(p))))] => p.clone(), _ => panic!("{} letters: {r:?}", name.len()) };
        assert_eq!((std::fs::read(disk::raw(&lies)).unwrap(), std::fs::read(disk::raw(&p)).unwrap()), (b"at first".to_vec(), b"by the person, later".to_vec()));
        disk::delete_all(&place).unwrap();
    }
}

// --- with somebody else at work

/// A folder that was named by itself goes, and another one is made in its place: Windows does not tell of all that was in the first.
#[test]
fn a_named_folder_is_taken_away_and_made_again() {
    let w = Work::new("again");
    let all = ["out/a.txt", "out/b.txt", "out/deep/c.txt"];
    for n in all { w.file(n, &format!("before {n}")); }
    let mut k = w.keep();
    k.before(&[w.path("out")]);
    assert!(k.not_kept(&[w.path("out")]).is_empty());
    std::fs::remove_dir_all(w.path("out")).unwrap();
    std::fs::create_dir_all(w.path("out/new")).unwrap();
    let s = k.seen_all();
    // A folder that is gone tells it for what was in it, when Windows has told of the folder.
    let missing: Vec<&str> = all.into_iter().filter(|n| !w.path(n).ancestors().any(|a| s.kept.contains(&Changed::Gone(a.into())))).collect();
    assert!(missing.is_empty(), "{missing:?} not kept: {:?}\nleft {:?} blind {}", s.kept, s.left, s.is_blind);
    let id = k.end().unwrap().id;
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    for n in all { assert_eq!(std::fs::read_to_string(w.path(n)).unwrap_or_default(), format!("before {n}"), "{r:?}"); }
}
/// So much at once that Windows leaves some of it out of what it tells. What was stood for comes back all the same.
#[test]
fn more_than_windows_has_time_to_tell_of() {
    let w = Work::new("much");
    let many = number("WF_RUNS", 9000) as usize;
    let names: Vec<std::path::PathBuf> = (0..many).map(|i| w.path(&format!("folder {:02}/a file with a rather long name {i:05}.txt", i % 40))).collect();
    std::thread::scope(|s| for some in names.chunks(many / 8 + 1) { s.spawn(move || for p in some { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, format!("before {}", p.display())).unwrap(); }); });
    let was = w.state();
    let mut k = w.keep();
    k.before(&[w.path("")]);
    let from = Instant::now();
    while !k.not_kept(&[w.path("")]).is_empty() { assert!(from.elapsed() < Duration::from_secs(60), "{:?}", k.not_kept(&[w.path("")])); std::thread::sleep(Duration::from_millis(50)); }
    println!("all had after {:?}", from.elapsed());
    let from = Instant::now();
    std::thread::scope(|s| for some in names.chunks(many / 16 + 1) { s.spawn(move || for p in some { std::fs::write(p, "by the command").unwrap(); std::fs::write(p, "and once more").unwrap(); std::fs::remove_file(p).unwrap(); }); });
    println!("done in {:?}", from.elapsed());
    let s = k.seen_all();
    println!("{} kept, {} left, blind: {}, after {:?}", s.kept.len(), s.left.len(), s.is_blind, from.elapsed());
    let id = k.end().unwrap().id;
    let r = undo(&w.undo, &id, &Stop::new()).unwrap();
    let now = w.state();
    let gone: Vec<&String> = was.iter().filter(|(k, v)| now.get(*k) != Some(v)).map(|(k, _)| k).collect();
    assert!(gone.is_empty(), "{} of {many} did not come back, {} of {} said to be undone: {:?}", gone.len(), r.iter().filter(|r| r.1.is_ok()).count(), r.len(), &gone[..gone.len().min(3)]);
}
