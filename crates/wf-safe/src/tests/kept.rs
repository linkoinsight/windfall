//! What goes free because a copy was taken: then each place it changes has to be told, or the copy is of something else.

use super::*;

#[test]
fn what_goes_free_for_its_copy_tells_each_place() {
    let mut wrong = Vec::new();
    for line in list("kept.txt").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let asks = line.strip_prefix("! ");
        let mut parts = asks.unwrap_or(line).split(" ¦ ");
        let what = parts.next().unwrap_or("");
        let told: Vec<&str> = parts.collect();
        let c = command(what, &[]);
        let goes = Judge::new(Mode::Risky, Who::Person, "").judge(&Act::Command { line: what.into(), folder: "C:\\Users\\eva\\Projects\\a".into(), is_kept: c.is_sure, scripts: vec![] }) == Verdict::Go;
        if goes != asks.is_none() || goes && c.changes != told { wrong.push(format!("{what}\n    {} {:?}", if goes { "goes" } else { "asks" }, c.changes)); }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
