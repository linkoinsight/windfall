//! What 0.17's tools were called and took, as scripts, and what came of them in the form its tools program reads.
use crate::Asked;
use wf_base::json::{Json, write_str};
use wf_base::obj;

/// In small or large letters, as 0.17 read them.
fn of<'a>(j: &'a Json, key: &str) -> &'a Json { j.entries().iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map_or(&Json::Null, |(_, v)| v) }
fn text(j: &Json, key: &str) -> Option<String> { of(j, key).str().filter(|s| !s.trim().is_empty()).map(quoted) }
fn quoted(s: &str) -> String { let mut out = String::new(); write_str(&mut out, s); out }

/// A window by its handle. One that is gone is told: another is never taken for it.
fn window(handle: Option<i64>) -> String {
    handle.map_or_else(|| "let w;\n".into(), |h| format!("let w = windows().find(w => w.id === {h});\nif (!w) throw new Error(\"window {h} is not there any more: ask for the windows again\");\n"))
}

pub fn old(method: &str, params: &Json) -> Result<Asked, String> {
    let method = method.to_ascii_lowercase();
    let ours = Ok(Asked::Script);
    let script = match method.strip_prefix("desktop_").unwrap_or(&method) {
        "ping" => return Ok(Asked::Ping),
        "memory_list" => return Ok(Asked::Memory),
        "get_world" => "look();".into(),
        "list_windows" => "windows().map(w => ({windowHandle: w.id, title: w.title, app: w.app, front: w.front, state: w.state}));".into(),
        "inspect" => format!("{}look(w, {{all: {}}});", window(of(params, "windowHandle").int()), of(params, "includeText").is_true()),
        "screenshot" => {
            let numbers = of(params, "annotateSetOfMark").bool() != Some(false);
            match of(params, "windowHandle").int() { None if of(params, "scope").text().eq_ignore_ascii_case("full_desktop") => "picture(\"screen\");".into(), h => window(h) + if numbers { "look(w, {picture: true});" } else { "picture(w);" } }
        }
        "act_batch" => acts(params)?,
        "background_browser" | "web_beside" => pages(params)?,
        "overlay_guide" => guide(params)?,
        "show_card" | "show_hud_card" => { let t: Vec<&str> = [of(params, "title").text(), of(params, "body").text()].into_iter().filter(|t| !t.trim().is_empty()).collect(); if t.is_empty() { return Err("the card needs a \"body\"".into()); } format!("done({});", quoted(&t.join("\n"))) }
        "speak" => format!("say({});", text(params, "text").ok_or("say what: \"text\"; whether answers are read aloud is set by the person, in Windfall")?),
        "memory_remember" => match (text(params, "key"), text(params, "value")) { (Some(k), Some(v)) => format!("remember({k}, {v});"), _ => return Err("both \"key\" and \"value\" are needed".into()) },
        "facts" => facts(params)?,
        "overlay_clear" => return Err("what show() points out goes by itself when the person has done it: nothing has to be cleared".into()),
        "safety_status" => return Err("Windfall judges each act by itself now: send a script, and what is not to be done is told where it stands".into()),
        "set_safety_mode" => return Err("how much Windfall asks is set by the person, in its settings: send a script, and Windfall asks them where it must".into()),
        "reset_emergency_stop" => return Err("a stop ends only what was going on: send a new script".into()),
        "voice_toggle" | "session_control" => return Err("listening, dictating and settings are the person's: tell them to do it in Windfall with the talk key or its window".into()),
        "macro_list" | "macro_run" => return Err("routines are the person's: they say its words to Windfall; send a script that does the same instead".into()),
        "macro_save_last" => return Err("only the person can save a routine: tell them to say \"save that as\" and a name to Windfall".into()),
        "memory_forget" => return Err("only the person can have something forgotten: tell them to say it to Windfall or use its window".into()),
        "job" | "later" => return Err("only the person can begin a job or arrange something for later: tell them to ask Windfall, or do it yourself now with a script".into()),
        "keep" => return Err("Windfall keeps what a script changes by itself: send only the script".into()),
        _ => return Err(format!("there is no \"{}\": use \"script\" with {{\"script\": \"look();\"}}", wf_base::text::one_line(&method, 60))),
    };
    ours.map(|a| a(script))
}

fn acts(params: &Json) -> Result<String, String> {
    if of(params, "dryRunOverride").is_true() { return Err("nothing is done for a trial any more: use look() to see what is there, and leave \"dryRunOverride\" out to have it done".into()); }
    let steps = of(params, "steps").list();
    if steps.is_empty() { return Err("give at least one of the \"steps\", or better a script".into()); }
    let mut s = wf_keep::script_of(steps)?;
    let look = match of(params, "thenLook").text().to_ascii_lowercase().as_str() { "controls" => "look();", "text" => "text();", "screenshot" => "picture();", _ => "" };
    if !look.is_empty() { if !s.ends_with('\n') { s.push('\n'); } s.push_str(look); }
    Ok(s)
}

fn pages(params: &Json) -> Result<String, String> {
    let steps = of(params, "steps").list();
    let mut s = String::new();
    for (i, step) in steps.iter().enumerate() {
        let (what, n) = (of(step, "do").text().to_ascii_lowercase(), i + 1);
        // By its name when there is no number.
        let on = || of(step, "id").int().map(|i| i.to_string()).or_else(|| text(step, "name")).ok_or(format!("step {n}: say on what, with \"id\" or \"name\""));
        let written = || of(step, "text").str().map(quoted).ok_or(format!("step {n} needs \"text\""));
        let one = match what.as_str() {
            "open" | "sign_in" => (match text(step, "url") {
                Some(u) if i == 0 => format!("let page = web.open({u});"),
                Some(u) => format!("page.open({u});"),
                None if i > 0 && what == "sign_in" => String::new(),
                None => return Err(format!("step {n} needs a \"url\"")),
            }) + if what == "sign_in" { "\npage.show();" } else { "" },
            _ if i == 0 => return Err("a page is there only for as long as one script runs: begin the steps with {\"do\": \"open\", \"url\": \"...\"}, or better send it all as one script with let page = web.open(url)".into()),
            "press" => format!("page.click({});", on()?),
            "type" if of(step, "id").is_null() && text(step, "name").is_none() => return Err(format!("step {n}: say in which field, with \"id\" or \"name\"")),
            "type" => format!("page.set({}, {}{});", on()?, written()?, if of(step, "enter").is_true() { ", {enter: true}" } else { "" }),
            "choose" => format!("page.set({}, {});", on()?, written()?),
            "key" => format!("page.key({});", text(step, "key").ok_or(format!("step {n} needs a \"key\""))?),
            "scroll" => { let far = of(step, "screens").num().unwrap_or(1.0); vec![format!("page.scroll(\"{}\");", if far < 0.0 { "up" } else { "down" }); (far.abs().round() as usize).clamp(1, 20)].join("\n") }
            "back" => "page.back();".into(),
            // Every act waits by itself, and it is looked at in the end anyway.
            "wait" | "read" => continue,
            _ => return Err(format!("step {n}: there is no \"{}\"; there is open, press, type, choose, key, scroll, back, read and sign_in", wf_base::text::one_line(&what, 40))),
        };
        s.push_str(one.trim_start());
        s.push('\n');
    }
    if s.is_empty() { return Err("give at least one step, such as {\"do\": \"open\", \"url\": \"https://...\"}".into()); }
    if of(params, "picture").is_true() { s.push_str("page.picture();\n"); }
    s.push_str(if of(params, "whole").is_true() { "page.text();" } else { "page.look();" });
    Ok(s)
}

fn guide(params: &Json) -> Result<String, String> {
    let (step, mut all) = (|a: &Json| of(a, "stepNumber").int().unwrap_or(0), Vec::<&Json>::new());
    // As good as always they come in their order.
    for a in of(params, "annotations").list().iter().take(100) { let at = all.iter().rposition(|b| step(b) <= step(a)).map_or(0, |i| i + 1); all.insert(at, a); }
    let mut each = Vec::new();
    for (i, a) in all.iter().enumerate() {
        let at = match (of(a, "elementId").int(), of(a, "bounds")) {
            (Some(n), _) => n.to_string(),
            (None, b) if of(a, "inPicture").is_true() && of(b, "x").num().is_some() && of(b, "y").num().is_some() => {
                let middle = |from: &str, long: &str| (of(b, from).num().unwrap_or(0.0) + of(b, long).num().unwrap_or(0.0) / 2.0).round() as i64;
                format!("{{x: {}, y: {}}}", middle("x", "width"), middle("y", "height"))
            }
            _ => return Err("say what to point at with \"elementId\", the number look() gives, or with \"bounds\" in the latest picture and \"inPicture\": true".into()),
        };
        let words = text(a, "label").or_else(|| if i == 0 { text(params, "bannerText") } else { None }).unwrap_or_else(|| "\"\"".into());
        each.push(format!("[{at}, {words}]"));
    }
    if each.is_empty() { return Err("give at least one of the \"annotations\", or use show(target, words)".into()); }
    Ok(format!("show([{}]);", each.join(", ")))
}

fn facts(params: &Json) -> Result<String, String> {
    let about = of(params, "about");
    let asked: Vec<&str> = about.str().into_iter().chain(about.list().iter().filter_map(Json::str)).collect();
    let (mut lines, mut not) = (Vec::<String>::new(), Vec::new());
    for a in asked {
        let now = match a.to_ascii_lowercase().as_str() { "computer" | "graphics" => "computer", "disks" => "disks", "battery" => "battery", "busy" => "programs", "network" => "network", "sound" => "sound", _ => { not.push(a); continue } };
        let line = format!("facts(\"{now}\");");
        if !lines.contains(&line) { lines.push(line); }
    }
    if !not.is_empty() { let why = format!("there are no facts about {}: use run(), wmi() or reg() in a script", wf_base::text::one_line(&not.join(", "), 200)); if lines.is_empty() { return Err(why); } lines.push(format!("{};", quoted(&why))); }
    if lines.is_empty() { lines.push("facts();".into()); }
    Ok(lines.join("\n"))
}

/// 0.17's tools program takes these apart again and passes on what it knows: the text has to stand where it looks for one.
pub fn told(method: &str, text: String, picture: Option<(String, &'static str)>) -> Result<Json, String> {
    let window = || obj! { "title": "", "processName": "" };
    let tree = |t: String| obj! { "targetWindow": window(), "elements": vec![obj! { "id": 0, "controlType": t, "name": "" }] };
    Ok(match method.strip_prefix("desktop_").unwrap_or(method) {
        "get_world" => obj! { "activeWindow": window(), "visibleWindows": Json::List(Vec::new()), "activeUiTree": tree(text) },
        "inspect" => tree(text),
        // Without one it would say that the screen is as it was.
        "screenshot" => { let Some((b, t)) = picture else { return Err(if text.is_empty() { "no picture could be taken".into() } else { text }) }; obj! { "unchanged": false, "imageBase64": b, "mimeType": t, "imageWidth": 0, "imageHeight": 0, "sourceBounds": Json::map(), "hashHex": "", "numbers": text } }
        "background_browser" | "web_beside" => obj! { "succeeded": true, "text": text }.with_some("pictureBase64", picture.map(|p| p.0)),
        _ => obj! { "told": text }.with_some("screenshot", picture.map(|(b, t)| obj! { "imageBase64": b, "mimeType": t })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn script(method: &str, params: &str) -> String {
        match old(method, &Json::parse(params).unwrap()) { Ok(Asked::Script(s)) => { if let Err(w) = wf_lang::parse(&s) { panic!("{method} {params}: {w:?}\n{s}"); } s } r => panic!("{method} {params}: {r:?}") }
    }
    fn no(method: &str, params: &str) -> String { match old(method, &Json::parse(params).unwrap()) { Err(e) => e, r => panic!("{method} {params}: {r:?}") } }

    #[test]
    fn what_sees_acts_and_reads_is_a_script() {
        assert_eq!(script("desktop_get_world", r#"{"forceRefresh":true}"#), "look();");
        assert_eq!(script("get_world", "null"), "look();");
        assert!(script("list_windows", "{}").contains("windowHandle: w.id"));
        assert_eq!(script("desktop_inspect", "{}"), "let w;\nlook(w, {all: false});");
        let s = script("desktop_inspect", r#"{"WindowHandle":123456,"includeText":true}"#);
        assert!(s.contains("w.id === 123456") && s.contains("throw") && s.ends_with("look(w, {all: true});"));
        assert_eq!(script("screenshot", r#"{"scope":"full_desktop"}"#), "picture(\"screen\");");
        assert_eq!(script("screenshot", "{}"), "let w;\nlook(w, {picture: true});");
        assert!(script("screenshot", r#"{"windowHandle":5,"annotateSetOfMark":false}"#).ends_with("picture(w);"));
        assert_eq!(script("desktop_show_card", r#"{"title":"Klart","body":"Rad \"ett\"\nrad två"}"#), r#"done("Klart\nRad \"ett\"\nrad två");"#);
        assert_eq!(script("speak", r#"{"text":"Hej \u2028 `${1}`"}"#), "say(\"Hej \\u2028 `${1}`\");");
        assert_eq!(script("memory_remember", r#"{"key":"city","value":"Umeå"}"#), "remember(\"city\", \"Umeå\");");
        assert_eq!(script("facts", r#"{"about":["computer","graphics","disks","installed"]}"#), "facts(\"computer\");\nfacts(\"disks\");\n\"there are no facts about installed: use run(), wmi() or reg() in a script\";");
        assert_eq!(script("facts", "{}"), "facts();");
        assert_eq!((old("ping", &Json::Null), old("desktop_memory_list", &Json::Null)), (Ok(Asked::Ping), Ok(Asked::Memory)));
    }

    #[test]
    fn steps_are_acts() {
        let s = script("desktop_act_batch", r#"{"intentSummary":"x","steps":[{"kind":"OpenOrFocusApp","appOrTitle":"Notepad"},{"kind":"TypeText","text":"hej"},{"kind":"KeyCombo","keys":"Ctrl+S"}],"thenLook":"controls"}"#);
        assert!(s.contains("open(\"Notepad\")") && s.contains("hej") && s.to_lowercase().contains("ctrl+s") && s.ends_with("\nlook();"), "{s}");
        assert!(script("act_batch", r#"{"steps":[{"kind":"ClickXy","x":10,"y":20,"inPicture":true}],"thenLook":"screenshot"}"#).ends_with("\npicture();"));
        assert!(no("act_batch", r#"{"steps":[{"kind":"InvokeOrClickId","elementId":3}],"dryRunOverride":true}"#).contains("nothing is done for a trial"));
        assert!(no("act_batch", r#"{"steps":[]}"#).contains("at least one"));
        assert!(!no("act_batch", r#"{"steps":[{"kind":"FlyAway"}]}"#).is_empty());
    }

    #[test]
    fn pages_are_opened_and_worked_in() {
        let s = script("desktop_background_browser", r#"{"label":"x","picture":true,"steps":[{"do":"open","url":"https://example.com/?q=\"a\""},{"do":"wait"},{"do":"press","id":7,"name":"Next"},{"do":"type","name":"Search","text":"två","enter":true},{"do":"choose","id":4,"text":"Blue"},{"do":"key","key":"Enter"},{"do":"scroll","screens":-2},{"do":"back"},{"do":"open","url":"https://example.org"},{"do":"sign_in"}]}"#);
        assert_eq!(s, "let page = web.open(\"https://example.com/?q=\\\"a\\\"\");\npage.click(7);\npage.set(\"Search\", \"två\", {enter: true});\npage.set(4, \"Blue\");\npage.key(\"Enter\");\npage.scroll(\"up\");\npage.scroll(\"up\");\npage.back();\npage.open(\"https://example.org\");\npage.show();\npage.picture();\npage.look();");
        assert!(script("web_beside", r#"{"steps":[{"do":"sign_in","url":"https://example.com"}],"whole":true}"#).ends_with("page.show();\npage.text();"));
        assert!(no("web_beside", r#"{"steps":[{"do":"press","id":7}]}"#).contains("begin the steps with"));
        assert!(no("web_beside", r#"{"steps":[{"do":"open","url":"a"},{"do":"dance"}]}"#).contains("step 2"));
        assert!(no("web_beside", r#"{"steps":[{"do":"open","url":"a"},{"do":"type","text":"x"}]}"#).contains("which field"));
        assert!(no("web_beside", "{}").contains("at least one"));
    }

    #[test]
    fn places_are_pointed_out() {
        assert_eq!(script("overlay_guide", r#"{"bannerText":"So here","annotations":[{"elementId":9,"label":"then this","stepNumber":2},{"inPicture":true,"bounds":{"x":10,"y":20,"width":30,"height":41},"stepNumber":1}]}"#), "show([[{x: 25, y: 41}, \"So here\"], [9, \"then this\"]]);");
        assert!(no("overlay_guide", r#"{"annotations":[{"bounds":{"x":1,"y":2,"width":3,"height":4}}]}"#).contains("elementId"));
    }

    #[test]
    fn every_old_name_has_an_answer_and_none_changes_how_much_is_asked() {
        // 0.17's methods, and what its tools were called.
        let methods = ["ping", "list_windows", "inspect", "get_world", "screenshot", "act_batch", "web_beside", "overlay_guide", "overlay_clear", "show_hud_card", "safety_status", "set_safety_mode", "reset_emergency_stop", "speak", "voice_toggle", "session_control", "macro_list", "macro_run", "macro_save_last", "memory_list", "memory_remember", "memory_forget", "job", "later", "facts", "keep"];
        let tools = ["get_world", "list_windows", "inspect", "screenshot", "act_batch", "background_browser", "overlay_guide", "overlay_clear", "show_card", "safety_status", "speak", "session_control", "macro_list", "macro_run", "macro_save_last", "memory_list", "memory_remember", "memory_forget", "job", "later", "facts", "keep"].map(|t| format!("desktop_{t}"));
        assert_eq!(methods.len() + tools.len(), 48);
        let all = Json::parse(r#"{"text":"a","title":"a","body":"b","key":"k","value":"v","name":"n","action":"start_dictation","mode":"FullLive","about":["disks"],"steps":[{"do":"open","url":"https://example.com","kind":"OpenUrl"}],"annotations":[{"elementId":1}],"always":true}"#).unwrap();
        let (mut told, mut refused) = (0, Vec::new());
        for m in methods.iter().map(|m| m.to_string()).chain(tools) {
            for p in [&all, &Json::Null, &Json::map(), &wf_base::arr![1, "x"]] {
                match old(&m, p) {
                    Ok(Asked::Script(s)) => { assert!(wf_lang::parse(&s).is_ok(), "{m}: {s}"); }
                    Ok(_) => {}
                    Err(e) => assert!(!e.contains("there is no \"") && e.len() > 12, "{m}: {e}"),
                }
            }
            match old(&m, &all) { Ok(_) => told += 1, Err(_) => refused.push(m) }
        }
        refused.iter_mut().for_each(|r| *r = r.replace("desktop_", ""));
        refused.sort(); refused.dedup();
        assert_eq!(refused, ["job", "keep", "later", "macro_list", "macro_run", "macro_save_last", "memory_forget", "overlay_clear", "reset_emergency_stop", "safety_status", "session_control", "set_safety_mode", "voice_toggle"]);
        assert_eq!(told, 48 - 13 - 10);
        assert!(no("hack_it", "{}").contains("use \"script\""));
    }

    #[test]
    fn the_old_program_finds_the_text_and_the_picture() {
        let p = || Some(("QUJD".to_string(), "image/png"));
        let told = |m: &str, t: &str, p| super::told(m, t.into(), p).unwrap();
        assert_eq!(super::told("screenshot", "not here".into(), None).unwrap_err(), "not here");
        assert_eq!(told("inspect", "[1] Button", None).at("elements.0.controlType").text(), "[1] Button");
        assert_eq!(told("desktop_screenshot", "t", p()).to_string(), r#"{"unchanged":false,"imageBase64":"QUJD","mimeType":"image/png","imageWidth":0,"imageHeight":0,"sourceBounds":{},"hashHex":"","numbers":"t"}"#);
        assert_eq!(told("web_beside", "t", p()).to_string(), r#"{"succeeded":true,"text":"t","pictureBase64":"QUJD"}"#);
        assert_eq!(told("act_batch", "t", p()).to_string(), r#"{"told":"t","screenshot":{"imageBase64":"QUJD","mimeType":"image/png"}}"#);
        assert_eq!(told("speak", "t", None).to_string(), r#"{"told":"t"}"#);
    }
}
