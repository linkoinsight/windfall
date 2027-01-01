use super::*;
use crate::{Activity, Entry, Went};
use std::time::Instant;

fn entry(i: usize) -> Entry { Entry { at: 1.79e12 + i as f64, said: format!("Öppna sak {i}"), answer: "Klart".into(), acts: svs(&["opened Paint", "pressed \"OK\""]), went: Went::Well, kept: None, request: format!("r{i}"), first_ms: Some(120), all_ms: 900 } }

#[test]
fn added_marked_and_read_from_its_end() {
    let f = Folder::new();
    let (mut a, t) = Activity::open(&f);
    assert!(t.is_empty() && a.last(5).is_empty());
    for i in 0..5 { a.add(entry(i)).unwrap(); }
    let is: Vec<Entry> = (0..5).rev().map(entry).collect();
    assert_eq!((a.last(100), a.last(2), a.last(0)), (is.clone(), is[..2].to_vec(), vec![]));
    a.set_kept("r3", "k1").unwrap();
    a.mark("r3", Went::Unsure).unwrap();
    a.mark("r3", Went::Undone).unwrap();
    a.mark("nothing", Went::Badly).unwrap();
    let got = Activity::open(&f).0.last(3);
    assert_eq!((got[1].went, got[1].kept.as_deref(), got[0].clone(), got[2].clone()), (Went::Undone, Some("k1"), entry(4), entry(2)));
    a.clear().unwrap();
    a.clear().unwrap();
    assert!(a.last(5).is_empty() && !f.has("audit.jsonl"));
}

/// It was stopped, gone on with and finished, and is taken back once: nothing offers that again.
#[test]
fn what_is_marked_of_a_job_is_about_each_time_it_ended() {
    let f = Folder::new();
    let (mut a, _) = Activity::open(&f);
    let ended = |i: usize, went: Went, kept: &str| Entry { request: "job:7".into(), went, kept: Some(kept.into()), ..entry(i) };
    let is = |a: &Activity| a.last(9).into_iter().map(|e| (e.went, e.kept.unwrap_or_default())).collect::<Vec<_>>();
    a.add(ended(0, Went::Stopped, "k1")).unwrap();
    a.add(ended(1, Went::Well, "k1,k2")).unwrap();
    a.set_kept("job:7", "k2").unwrap();
    assert_eq!(is(&a), [(Went::Well, "k2".to_string()), (Went::Stopped, "k2".into())]);
    a.mark("job:7", Went::Undone).unwrap();
    assert_eq!(is(&a), [(Went::Undone, "k2".to_string()), (Went::Undone, "k2".into())]);
    // Gone on with once more after that: only that can be taken back.
    a.add(ended(2, Went::Well, "k3")).unwrap();
    assert_eq!(is(&a), [(Went::Well, "k3".to_string()), (Went::Undone, "k2".into()), (Went::Undone, "k2".into())]);
    // Anything else that has the name of an old one is not that one.
    for _ in 0..2 { a.add(entry(5)).unwrap(); }
    a.mark("r5", Went::Undone).unwrap();
    assert_eq!(a.last(2).iter().map(|e| e.went).collect::<Vec<_>>(), [Went::Undone, Went::Well]);
}

#[test]
fn a_line_cut_in_the_middle_costs_one_line() {
    let f = Folder::new();
    let (mut a, _) = Activity::open(&f);
    for i in 0..3 { a.add(entry(i)).unwrap(); }
    let whole = std::fs::read(f.join("audit.jsonl")).unwrap();
    let last = whole[..whole.len() - 1].iter().rposition(|b| *b == b'\n').unwrap() + 1;
    for n in (last..whole.len()).step_by(7) {
        f.put("audit.jsonl", &whole[..n]);
        assert_eq!(a.last(10).len(), 2);
        a.add(entry(9)).unwrap();
        assert_eq!(a.last(10).iter().map(|e| e.request.clone()).collect::<Vec<_>>(), ["r9", "r1", "r0"]);
    }
    f.put("audit.jsonl", b"\0\0\0\0");
    a.add(entry(1)).unwrap();
    assert_eq!(a.last(10), [entry(1)]);
}

#[test]
fn long_lines_and_secrets() {
    let f = Folder::new();
    let (mut a, _) = Activity::open(&f);
    // Longer than a piece that is read, before and after others.
    f.put("audit.jsonl", format!("{{\"eventType\":\"assistant_answered\",\"summary\":\"{}\",\"succeeded\":true,\"timestampUtc\":\"2026-12-01T10:00:00Z\"}}\n", "å".repeat(200_000)));
    a.add(Entry { answer: "x".repeat(10_000), acts: vec!["type the password hunter2xY9!".into(), "with 4111 1111 1111 1111".into()], ..entry(1) }).unwrap();
    let l = a.last(5);
    assert_eq!((l.len(), l[0].answer.chars().count(), l[1].answer.chars().count()), (2, 2000, 200_000));
    let text = f.text("audit.jsonl");
    assert!(!text.contains("hunter2") && !text.contains("4111") && l[0].acts == ["•••", "•••"], "{:?}", l[0].acts);
}

#[test]
fn halved_and_quick() {
    let f = Folder::new();
    let (mut a, _) = Activity::open(&f);
    let mut text = String::new();
    // As much as is kept: old lines that nobody wants to read among ours.
    a.add(entry(0)).unwrap();
    let ours = f.text("audit.jsonl");
    while text.len() < 3_990_000 { text.push_str("{\"timestampUtc\":\"2026-12-01T10:00:00Z\",\"eventType\":\"screen_read\",\"mode\":\"tieredLive\",\"summary\":\"something nobody asks for\",\"succeeded\":true}\n"); text.push_str(&ours); }
    f.put("audit.jsonl", &text);
    // The quickest of ten: the others tell how busy the computer is.
    let last = (0..10).map(|_| { let t = Instant::now(); assert_eq!(a.last(100).len(), 100); t.elapsed() }).min().unwrap();
    let t = Instant::now();
    a.add(entry(1)).unwrap();
    let add = t.elapsed();
    let mut n = 0;
    let mut slowest = std::time::Duration::ZERO;
    while f.join("audit.jsonl").metadata().unwrap().len() > 3_000_000 { let t = Instant::now(); a.add(entry(n)).unwrap(); slowest = slowest.max(t.elapsed()); n += 1; assert!(n < 1000); }
    let long = f.join("audit.jsonl").metadata().unwrap().len();
    println!("the last 100 of 4 MB in {last:?}, one more in {add:?}, halved in {slowest:?}");
    assert!((1_990_000..2_010_000).contains(&long), "{long}");
    let l = a.last(3);
    assert!(l[0] == entry(n - 1) && f.text("audit.jsonl").starts_with('{') && f.names().len() == 1);
    assert!(last.as_millis() < 100, "{last:?}");
}

#[test]
fn as_0_17_wrote_it() {
    let f = Folder::new();
    let line = |kind: &str, summary: &str, ok: bool, mode: &str| wf_base::obj! { "timestampUtc": "2026-12-01T10:00:00.1234567+00:00", "eventType": kind, "mode": mode, "windowTitle": "secret title", "processName": "x", "summary": summary, "succeeded": ok, "detail": Json::Null }.to_string();
    let live = "tieredLive";
    f.put("audit.jsonl", [line("voice_tier1_fastpath", "öppna paint -> open Paint", true, live), line("assistant_failed", "No answer", false, live), line("emergency_stop", "Stopped", true, live), line("action_executed", "Pressed OK", true, "dryRun"), line("screen_read", "x", true, live), "not json".into()].join("\r\n"));
    let l = Activity::open(&f).0.last(10);
    assert_eq!(l.iter().map(|e| (e.said.as_str(), e.answer.as_str(), e.went)).collect::<Vec<_>>(), [("", "Stopped", Went::Stopped), ("", "No answer", Went::Badly), ("öppna paint", "open Paint", Went::Well)]);
    assert_eq!(l[0].at, 1_796_119_200_123.0);
}
