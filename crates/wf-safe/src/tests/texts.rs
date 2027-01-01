//! The sentences of `crates/wf-words/texts/ask.*.json`: every language has all of them, with every gap, and all that the code asks for is there.

use super::*;
use std::collections::{BTreeMap, BTreeSet};

const LANGUAGES: [&str; 26] = ["en", "sv", "no", "da", "fi", "de", "nl", "fr", "es", "pt", "it", "ro", "pl", "cs", "sk", "hu", "hr", "sl", "bg", "el", "et", "lv", "lt", "ru", "uk", "mt"];
type Texts = BTreeMap<String, String>;

fn texts(lang: &str) -> Texts {
    let path = format!("{}/../wf-words/texts/ask.{lang}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let json = wf_base::json::Json::parse(&text).unwrap_or_else(|e| panic!("{path}: {} at {}", e.why, e.at));
    json.entries().iter().map(|(k, v)| (k.clone(), v.str().unwrap_or_else(|| panic!("{path}: {k}")).to_string())).collect()
}
fn gaps(text: &str) -> BTreeSet<&str> { text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|(g, _)| g).collect() }
fn say(t: &Texts, key: &str, with: &[(&str, &str)]) -> String {
    let mut out = t.get(key).unwrap_or_else(|| panic!("no text called {key}")).clone();
    for (name, value) in with { out = out.replace(&format!("{{{name}}}"), value); }
    out
}

#[test]
fn every_language_has_every_text_and_every_gap() {
    let en = texts("en");
    for lang in LANGUAGES {
        let t = texts(lang);
        assert_eq!(t.keys().collect::<Vec<_>>(), en.keys().collect::<Vec<_>>(), "{lang}");
        for (key, text) in &t {
            assert_eq!(gaps(text), gaps(en.get(key).unwrap()), "{lang} {key}: {text}");
            assert!(!text.trim().is_empty() && text.matches('{').count() == text.matches('}').count(), "{lang} {key}");
            // The place is put right after a word, so it brings its own space. Nothing else begins or ends with one.
            if key.starts_with("place.") { assert!(text.starts_with(' ') && !text.ends_with(' '), "{lang} {key}"); } else { assert_eq!(text.trim(), text, "{lang} {key}"); }
        }
        // What is new in this version was not left in English.
        if lang != "en" { for (key, text) in &t { assert!(text != en.get(key).unwrap() || text.chars().count() < 12, "{lang} {key} is in English"); } }
    }
}

#[test]
fn every_text_the_code_asks_for_is_there() {
    let en = texts("en");
    let mut used = BTreeSet::new();
    for source in [include_str!("../acts.rs"), include_str!("../command.rs"), include_str!("../commands.rs"), include_str!("../deed.rs"), include_str!("../keys.rs"), include_str!("../lib.rs"), include_str!("../places.rs"), include_str!("../press.rs")] {
        for part in source.split('"') { if part.strip_prefix("why.").is_some_and(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) { used.insert(part); } }
    }
    // It is never asked about.
    used.remove("why.ours");
    assert!(used.len() > 50);
    for key in &used { assert!(en.contains_key(*key), "{key}"); }
    for key in en.keys().filter(|k| k.starts_with("why.")) { assert!(used.contains(key.as_str()), "{key} is used by nobody"); }
}

#[test]
fn a_question_can_be_said_in_every_language() {
    let acts = ["press ¦ Button ¦ Send ¦ olk ¦ Letter - Outlook", "press ¦ Button ¦ Buy ¦ chrome ¦ Shop ¦ url: https://shop.example/a", "keys ¦ win+l ¦ ¦ ¦ explorer ¦ Program Manager", "write ¦ hello ¦ ¦ ¦ game ¦ Game", "open ¦ Runs ¦ C:\\a\\b.bat", "cmd ¦ git push", "file ¦ Remove ¦ C:\\a\\b.txt", "file ¦ Change ¦ C:\\a\\b.txt",
        "file ¦ Move ¦ C:\\Windows\\a ¦ C:\\b", "reg ¦ HKLM\\Software\\a ¦ 1", "close ¦ notepad ¦ *a.txt - Notepad ¦ unsaved", "drop ¦ a.jpg ¦ Item ¦ Recycle Bin ¦ explorer ¦ Program Manager", "remember ¦ The person likes tea", "step ¦ read ¦ Read key ¦ path: C:\\Users\\a\\.ssh\\id_rsa", "step ¦ delete ¦ Delete a.txt ¦ path: C:\\a.txt",
        "req ¦ POST ¦ https://a.example/x ¦ {}", "prog ¦ Outlook.Application ¦ Send", "keys ¦ delete ¦ List ¦ Files ¦ explorer ¦ Pictures ¦ chosen: a.jpg; b.jpg"];
    for lang in LANGUAGES {
        let t = texts(lang);
        for who in [Who::Person, Who::Later] {
            for a in acts {
                let Verdict::Ask(q) = Judge::new(Mode::Risky, who, "").judge(&act(a)) else { panic!("{a} is not asked about") };
                let s = |k: &str, w: &[(&str, &str)]| say(&t, k, w);
                for text in [q.title(s), q.note(s), q.yes(s)] { assert!(!text.is_empty() && !text.contains(['{', '}']) && !text.contains("  "), "{lang} {a}: {text}"); }
            }
        }
    }
    let t = texts("en");
    let ask = |a: &str| { let Verdict::Ask(q) = fresh(&act(a)) else { panic!("{a}") }; let s = |k: &str, w: &[(&str, &str)]| say(&t, k, w); (q.title(s), q.note(s), q.yes(s)) };
    assert_eq!(ask("press ¦ Button ¦ Send ¦ olk ¦ Letter - Outlook"), ("Press “Send” in Letter - Outlook?".into(), "This sends something to somebody.".into(), "Press it".into()));
    assert_eq!(ask("press ¦ Button ¦ Buy ¦ chrome ¦ Shop ¦ url: https://www.shop.example/a").0, "Press “Buy” on shop.example?");
    assert_eq!(ask("keys ¦ win+l ¦ ¦ ¦ explorer ¦ Program Manager").0, "Press win+l?");
    assert_eq!(ask("cmd ¦ git push"), ("Run this command?".into(), "This sends something to somebody.".into(), "Run it".into()));
    assert_eq!(ask("file ¦ Remove ¦ C:\\a\\b.txt").0, "Delete “b.txt”?");
    assert_eq!(ask("file ¦ RemoveMuch ¦ C:\\a\\Tax ¦ ¦ kept").0, "Delete “Tax”?");
    assert_eq!(ask("reg ¦ HKLM\\Software\\a ¦ 1").0, "Change this setting?");
}
