//! What has to be true of every text in every language.
use crate::pack::{FORM, FORMS, LANGUAGES};
use crate::{Meant, Words, answer, meant, number, words};
use std::collections::{BTreeMap, BTreeSet};

/// The keys of each area, as they stand in its English file.
fn areas() -> BTreeMap<String, Vec<String>> {
    std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/texts")).unwrap().flatten().filter_map(|f| {
        let area = f.file_name().to_str()?.strip_suffix(".en.json")?.to_string();
        let j = wf_base::json::Json::parse(&std::fs::read_to_string(f.path()).ok()?).ok()?;
        Some((area, j.entries().iter().map(|(k, _)| k.clone()).collect()))
    }).collect()
}
fn gaps(text: &str) -> BTreeSet<&str> { text.split('{').skip(1).filter_map(|t| t.split_once('}')).map(|t| t.0).collect() }
/// Each form with its sign, or the text itself.
fn forms(text: &str) -> Vec<(char, &str)> {
    match text.strip_prefix(FORM) { Some(all) => all.split(FORM).filter_map(|f| Some((f.chars().next()?, f.get(1..)?))).collect(), None => vec![(' ', text)] }
}

#[test]
fn nothing_is_missing_in_any_language() {
    let (mut wrong, mut several, mut letters) = (Vec::new(), 0, 0);
    let areas = areas();
    assert!(areas.len() >= 8, "{:?}", areas.keys());
    for (area, keys) in &areas {
        for key in keys {
            let english = words::raw(0, key);
            let wanted: BTreeSet<&str> = forms(english).iter().flat_map(|f| gaps(f.1)).collect();
            for (l, (code, ..)) in LANGUAGES.iter().enumerate() {
                let text = words::raw(l, key);
                letters += text.chars().count();
                if text.is_empty() { if area != "ask" { wrong.push(format!("{code} {key} is missing")); } continue; }
                let forms = forms(text);
                if forms[0].0 != ' ' {
                    several += 1;
                    for name in number::forms_of(code) {
                        let sign = (b'a' + FORMS.iter().position(|f| *f == name).unwrap() as u8) as char;
                        // "Every day" has a form of its own, and with it those who say only 1 with "one" need no other.
                        let only_for_1 = name == "one" && forms.iter().any(|f| f.0 == '1') && (2..200).all(|n| number::name_of(code, n) != "one");
                        if !only_for_1 && !forms.iter().any(|f| f.0 == sign) { wrong.push(format!("{code} {key} has no form for {name}")); }
                    }
                }
                for (sign, t) in &forms {
                    // "Every day" needs no number, and French says "0 fichier" with the form for one.
                    if gaps(t) != wanted && !(sign.is_ascii_digit() && t.chars().all(|c| c != '{')) { wrong.push(format!("{code} {key}: the gaps are {:?} and not {wanted:?}", gaps(t))); }
                    // A piece that is put into another text brings its own space: " in {place}".
                    let whole = if area == "ask" { t.strip_prefix(' ').unwrap_or(t) } else { t };
                    if whole.trim() != whole || t.contains("  ") || t.contains(['!', '"']) || t.is_empty() { wrong.push(format!("{code} {key}: a sign that does not belong there: {t}")); }
                    if key.starts_with("button.") && t.chars().count() > 24 { wrong.push(format!("{code} {key}: too long for a button: {t}")); }
                }
            }
        }
    }
    println!("{} keys, {several} texts with several forms, {letters} letters", areas.values().map(Vec::len).sum::<usize>());
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn every_key_is_in_the_list_for_the_others() {
    let list = include_str!("../KEYS.md");
    let missing: Vec<String> = areas().into_iter().filter(|(area, _)| area != "ask").flat_map(|(_, keys)| keys).filter(|k| !list.contains(&format!("`{k}`"))).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

/// What the texts tell people to say has to be understood.
#[test]
fn what_it_asks_people_to_say_is_understood() {
    let quoted = |text: &str| -> String {
        let marks: &[char] = &['“', '”', '„', '«', '»', '"'];
        text.split(marks).nth(1).unwrap_or_default().trim().to_string()
    };
    let mut wrong = Vec::new();
    for (code, ..) in LANGUAGES {
        let (w, one) = (Words::of(code), vec![code.to_string()]);
        let mut is = |key: &str, said: String, wanted: Meant| { let got = meant(&said, &one).map(|m| m.0); if got != Some(wanted) { wrong.push(format!("{code} {key}: {said:?} is {got:?}")); } };
        for (key, wanted) in [("dictate.on", Meant::Stop), ("guide.long", Meant::Yes), ("question.say", Meant::Yes), ("settings.quiet.note", Meant::Done), ("job.kept", Meant::Yes)] {
            is(key, quoted(&w.say(key, &[("title", "x")])), wanted);
        }
        // However many they are.
        for n in ["1", "2", "3", "5", "11", "20", "21"] { is("job.files", quoted(&w.say("job.files", &[("n", n)])), Meant::UndoJob); }
        for (key, wanted) in [("button.stop", Meant::Stop), ("button.cancel", Meant::Stop), ("button.yes", Meant::Yes), ("button.no", Meant::No), ("button.undo", Meant::Undo), ("button.go_on", Meant::Yes)] { is(key, w.say(key, &[]), wanted); }
        let said = quoted(&w.say("question.say.number", &[("n", "47")]));
        if answer(&said, "", "", &one).map(|a| (a.yes, a.number)) != Some((Some(true), Some(47))) { wrong.push(format!("{code}: {said:?} is no yes with 47")); }
    }
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn it_is_quick() {
    let clock = std::time::Instant::now();
    let sv = Words::of("sv");
    sv.say("leaf.done", &[]);
    let first = clock.elapsed();
    let clock = std::time::Instant::now();
    for _ in 0..100_000 { std::hint::black_box(sv.say(std::hint::black_box("undo.files"), &[("n", "3")])); }
    let each = clock.elapsed() / 100_000;
    println!("the first text took {first:?} (with unpacking, unless another test did it), each after that {each:?}");
    assert!(each.as_micros() < 20);
}
