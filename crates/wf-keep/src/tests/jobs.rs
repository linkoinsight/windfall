use super::*;
use crate::{JobState, Jobs};
use wf_base::obj;

#[test]
fn begun_put_and_found_again() {
    let f = Folder::new();
    let work = f.join("work");
    let (mut j, t) = Jobs::open(&f, &work);
    assert!(t.is_empty() && j.all().is_empty() && !work.exists());
    let mut a = j.begin("Report: 2026/Q4?", "Make a report of the year").unwrap();
    let b = j.begin("report 2026 q4", "Another").unwrap();
    let c = j.begin("", &"A very long goal without any title at all ".repeat(5)).unwrap();
    assert_eq!((a.folder.file_name().unwrap(), b.folder.file_name().unwrap(), a.state, a.title.as_str()), ("Report 2026 Q4".as_ref(), "report 2026 q4 2".as_ref(), JobState::Waits, "Report: 2026/Q4?"));
    assert!(a.folder.is_dir() && c.title.chars().count() <= 60 && a.id != b.id && b.id != c.id);
    a.state = JobState::Rests;
    (a.latest, a.session, a.until, a.said) = ("Half done".into(), Some("s1".into()), 1.8e12, svs(&["mer", "och mer"]));
    j.put(&a).unwrap();
    let mut b2 = b.clone();
    b2.state = JobState::Works;
    j.put(&b2).unwrap();
    // The program ends. Whoever worked at it is gone, and the rest is as it was.
    let (mut j, t) = Jobs::open(&f, &work);
    b2.state = JobState::Cut;
    assert!(t.is_empty());
    assert_eq!(j.all()[..2], [a.clone(), b2]);
    j.forget(&a.id).unwrap();
    j.forget("no such").unwrap();
    assert!(a.folder.is_dir() && Jobs::open(&f, &work).0.all().len() == 2);
    for s in [JobState::Waits, JobState::Rests, JobState::Done, JobState::Stopped, JobState::Failed, JobState::Cut] { let mut b = b.clone(); (b.state, b.is_told, b.ended) = (s, true, 1.7e12); j.put(&b).unwrap(); assert!(Jobs::open(&f, &work).0.all().contains(&b)); }
    for (t, g) in [("a", ""), ("", " ")] { assert!(j.begin(t, g).is_err()); }
}

#[test]
fn no_secret_reaches_the_disk() {
    let f = Folder::new();
    let (mut j, _) = Jobs::open(&f, &f.join("work"));
    let mut a = j.begin("Pay", "Pay the bill\nwith card 4111 1111 1111 1111\nand tell me").unwrap();
    // Whoever does it knows all of it, and the disk does not.
    assert!(a.goal.contains("4111"));
    a.answer = "The password is hunter2xY9!".into();
    j.put(&a).unwrap();
    let on_disk: String = f.names().iter().filter(|n| n.ends_with(".json")).map(|n| f.text(n)).collect();
    assert!(!on_disk.contains("4111") && !on_disk.contains("hunter2") && on_disk.contains("Pay the bill") && on_disk.contains("and tell me"), "{on_disk}");
    assert!(!j.begin("card 4111 1111 1111 1111", "x").unwrap().folder.to_string_lossy().contains("4111"));
}

#[test]
fn as_0_17_wrote_them() {
    let f = Folder::new();
    let one = |id: &str, title: &str, state: i64| obj! { "title": title, "goal": "g", "folder": "C:\\x", "begun": "2026-12-01T10:00:00+00:00", "state": state, "latest": "l", "answer": Json::Null, "ended": Json::Null, "said": wf_base::arr!["mer"], "queuedAt": "2026-12-01T09:00:00+00:00", "signInTo": "example.com", "id": id };
    f.put("job.json", one("a1", "The last", 0).pretty());
    f.put("job.line.json", obj! { "waiting": Json::List(vec![one("w1", "First in line", 5), one("w2", "Second", 5)]), "before": one("b1", "Before", 1), "heldUntil": Json::Null, "isStuck": false }.pretty());
    let (mut j, t) = Jobs::open(&f, &f.join("work"));
    assert!(t.is_empty());
    let state = |j: &Jobs, id: &str| j.all().iter().find(|j| j.id == id).map(|j| j.state);
    assert_eq!([state(&j, "a1"), state(&j, "w1"), state(&j, "w2"), state(&j, "b1")], [Some(JobState::Cut), Some(JobState::Waits), Some(JobState::Waits), Some(JobState::Done)]);
    // Gone on with, it gets its own file, with what only 0.17 knows of it; the old one stays and is not counted twice.
    let mut a = j.all().into_iter().find(|j| j.id == "a1").unwrap();
    a.state = JobState::Done;
    j.put(&a).unwrap();
    assert_eq!((f.json("job-a1.json").get("signInTo").text(), f.json("job.json").get("state").int()), ("example.com", Some(0)));
    let (mut j, _) = Jobs::open(&f, &f.join("work"));
    assert_eq!((j.all().len(), state(&j, "a1")), (4, Some(JobState::Done)));
    // Forgotten in every place it stands.
    for id in ["a1", "w1", "b1"] { j.forget(id).unwrap(); }
    let (j, _) = Jobs::open(&f, &f.join("work"));
    assert_eq!((j.all().len(), state(&j, "w2"), f.has("job.json")), (1, Some(JobState::Waits), false));
    assert_eq!(f.json("job.line.json").get("isStuck"), &Json::Bool(false));
}

#[test]
fn a_job_that_cannot_be_written() {
    let f = Folder::new();
    let (mut j, _) = Jobs::open(&f, &f.join("work"));
    let mut a = j.begin("One", "goal").unwrap();
    std::fs::create_dir(f.join(format!("job-{}.json.{}.tmp", a.id, std::process::id()))).unwrap();
    a.state = JobState::Done;
    assert!(j.put(&a).is_err());
    // What is known here is right all the same, and the file is the one before.
    assert_eq!((j.all()[0].state, Jobs::open(&f, &f.join("work")).0.all()[0].state), (JobState::Done, JobState::Waits));
    // An id from outside is no way to another folder.
    let mut b = a.clone();
    b.id = "..\\..\\evil".into();
    j.put(&b).unwrap();
    assert!(f.names().iter().any(|n| n.starts_with("job-") && n.contains("evil")), "{:?}", f.names());
}
