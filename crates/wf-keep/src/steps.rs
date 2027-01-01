//! The steps of 0.17, in its routines and through the pipe, as a script that does the same.
use crate::disk::of;
use wf_base::json::Json;

/// A name between `{{` and `}}` in a step, and the name the script has for it.
pub(crate) struct Slot { pub name: String, pub js: String }

const KINDS: [&str; 23] = ["clickId", "invokeOrClickId", "clickSemantic", "doubleClickId", "rightClickId", "hoverId", "clickXy", "doubleClickXy", "rightClickXy", "hoverXy", "typeText", "setValueOrType", "keyCombo", "scroll", "drag",
    "drawPath", "focusWindow", "openOrFocusApp", "openUrl", "launchApp", "snapWindow", "waitMs", "waitUiChange"];
/// What a script made here calls: nothing in it may be named so.
pub(crate) const VERBS: [&str; 14] = ["ask", "click", "doubleClick", "rightClick", "hover", "type", "set", "key", "scroll", "open", "focus", "place", "rest", "has"];
/// Kinds of controls that say which of two with the same name is meant. The rest (Pane, Custom, Window) say how it was made.
const CONTROLS: [&str; 12] = ["button", "splitbutton", "checkbox", "radiobutton", "edit", "hyperlink", "listitem", "combobox", "menuitem", "tabitem", "slider", "spinner"];
/// Keys whose names are written with a space by some.
const TWO_WORDS: [&str; 26] = ["pageup", "pagedown", "capslock", "numlock", "scrolllock", "printscreen", "spacebar", "backspace", "contextmenu", "windowskey", "uparrow", "downarrow", "leftarrow", "rightarrow", "arrowup", "arrowdown", "arrowleft",
    "arrowright", "volumeup", "volumedown", "volumemute", "nexttrack", "previoustrack", "playpause", "browserback", "browserforward"];
const ONLY_A_PLACE: &str = "this step was a place on the screen without a name, and what is there today is not known";

/// Steps as 0.17 has them (in its routines, and as other apps send them through the pipe) as a script that does the same. A step that cannot be
/// done any more is an error that says which it is and how to write it.
pub fn script_of(steps: &[Json]) -> Result<String, String> { script(steps, &[], false) }

/// `is_kept`: from a file, where numbers and places were those of another day.
pub(crate) fn script(steps: &[Json], slots: &[Slot], is_kept: bool) -> Result<String, String> {
    if steps.is_empty() { return Err("there are no steps".into()); }
    let mut s = Script { slots, is_kept, out: String::new(), front: None, follows: false, is_over: false };
    for (i, step) in steps.iter().enumerate() {
        if s.is_over { break; }
        s.step(step).map_err(|why| format!("step {}: {why}", i + 1))?;
    }
    // Only waits that every act now does by itself.
    if s.out.is_empty() { s.line("rest(100)".into()); }
    s.out.truncate(s.out.trim_end().len());
    Ok(s.out)
}

struct Script<'a> { slots: &'a [Slot], is_kept: bool, out: String, /** The program the last step was in. */ front: Option<String>, follows: bool, is_over: bool }

fn text<'a>(step: &'a Json, name: &str) -> Option<&'a str> { of(step, name).str().filter(|t| !t.trim().is_empty()) }
fn whole(step: &Json, name: &str) -> Option<i64> { let v = of(step, name); v.int().or_else(|| v.num().filter(|n| n.is_finite()).map(|n| n.round() as i64)).filter(|n| n.abs() < 1_000_000_000) }
fn squeezed(t: &str) -> String { t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// A text as JavaScript writes it. The two signs that end a line there and nowhere else are written as numbers.
pub(crate) fn quoted(t: &str) -> String { Json::from(t).to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029") }

enum Target { /** As JavaScript. */ Name(String), Number(i64), Place(i64, i64) }
impl Target { fn js(&self) -> String { match self { Target::Name(n) => n.clone(), Target::Number(n) => n.to_string(), Target::Place(x, y) => format!("{{ x: {x}, y: {y} }}") } } }

#[derive(Default)]
struct With(Vec<(&'static str, String)>);
impl With {
    fn and(mut self, name: &'static str, value: Option<String>) -> With { if let Some(v) = value { self.0.push((name, v)); } self }
    fn on(self, name: &'static str, is: bool) -> With { self.and(name, is.then(|| "true".into())) }
}
fn call(f: &str, mut args: Vec<String>, with: With) -> String {
    if !with.0.is_empty() { args.push(format!("{{ {} }}", with.0.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join(", "))); }
    format!("{f}({})", args.join(", "))
}

impl Script<'_> {
    fn line(&mut self, l: String) { self.out.push_str(&l); self.out.push_str(";\n"); }

    /// A text with the names between {{ and }} put in.
    fn js(&self, t: &str) -> String {
        let (mut parts, mut plain, mut rest) = (Vec::new(), String::new(), t);
        while let Some(i) = rest.find("{{") {
            let (before, from) = rest.split_at(i);
            plain.push_str(before);
            let slot = from.get(2..).and_then(|f| f.split_once("}}")).and_then(|(name, after)| Some((self.slots.iter().find(|s| s.name.trim().to_lowercase() == name.trim().to_lowercase())?, after)));
            if let Some((s, after)) = slot {
                if !plain.is_empty() { parts.push(quoted(&plain)); plain.clear(); }
                parts.push(s.js.clone());
                rest = after;
            } else { plain.push('{'); rest = from.get(1..).unwrap_or(""); }
        }
        plain.push_str(rest);
        if !plain.is_empty() || parts.is_empty() { parts.push(quoted(&plain)); }
        parts.join(" + ")
    }

    fn step(&mut self, step: &Json) -> Result<(), String> {
        let kind = match of(step, "kind") {
            Json::Str(k) => squeezed(k),
            k => match k.int().and_then(|i| KINDS.get(usize::try_from(i).ok()?)) {
                Some(k) => k.to_ascii_lowercase(),
                None if k.is_null() && whole(step, "waitMs").is_some() && step.entries().len() == 1 => "waitms".into(),
                None => return Err(format!("it has no kind. Kinds are {}", KINDS.join(", "))),
            },
        };
        let is_wait = matches!(kind.as_str(), "waitms" | "waituichange");
        let (app, program) = (text(step, "appOrTitle"), text(step, "program"));
        let within = app.or(program);
        let act = match kind.as_str() {
            "clickid" | "invokeorclickid" | "clicksemantic" | "clickxy" => self.press("click", step, within)?,
            "doubleclickid" | "doubleclickxy" => self.press("doubleClick", step, within)?,
            "rightclickid" | "rightclickxy" => self.press("rightClick", step, within)?,
            // What was under a place on another day is not there today, and pointing at it did nothing that lasts.
            "hoverid" | "hoverxy" if self.is_kept && text(step, "targetName").is_none() => return Ok(()),
            "hoverid" | "hoverxy" => self.press("hover", step, within)?,
            "typetext" | "setvalueortype" => self.write(step, within, kind == "setvalueortype")?,
            "keycombo" => self.keys(step, within)?,
            "scroll" => self.scroll(step, within),
            "drag" | "drawpath" => self.places(step, kind == "drag")?,
            "focuswindow" => vec![call("focus", vec![self.js(app.or(text(step, "targetName")).ok_or("say which window in appOrTitle, with its title or the name of its program")?)], With::default())],
            "openorfocusapp" | "launchapp" => {
                let what = app.or(text(step, "targetName")).or(text(step, "url")).or(text(step, "text")).ok_or("say what to open in appOrTitle")?;
                let mut acts = vec![call("open", vec![self.js(what)], With::default())];
                if of(step, "openNewTabIfRunning").is_true() { acts.push(call("key", vec![quoted("ctrl+n")], With::default().and("in", Some(self.js(what))))); }
                acts
            }
            "openurl" => {
                let what = text(step, "url").or(text(step, "text")).or(text(step, "value")).or(text(step, "targetName")).ok_or("say the address in url")?;
                vec![call("open", vec![self.js(what)], With::default().and("with", app.map(|a| self.js(a))))]
            }
            "snapwindow" => {
                let word = match squeezed(of(step, "snap").text()).as_str() {
                    w @ ("left" | "right" | "topleft" | "topright" | "bottomleft" | "bottomright") => w.to_string(),
                    "maximize" => "max".into(), "minimize" => "min".into(), "restore" => "normal".into(), "center" => "middle".into(),
                    _ => return Err("snap is one of left, right, topLeft, topRight, bottomLeft, bottomRight, maximize, minimize, restore, center".into()),
                };
                vec![call("place", within.map(|w| self.js(w)).into_iter().chain([quoted(&word)]).collect(), With::default())]
            }
            "waitms" | "waituichange" => {
                let (usual, least, most) = if kind == "waitms" { (120, 10, 10_000) } else { (1200, 80, 8_000) };
                let ms = whole(step, "timeoutMs").or(whole(step, "waitMs")).unwrap_or(usual).clamp(least, most);
                // Every act now waits until what it brought up is there, so a short wait after one has nothing left to wait for. A long one is for something else, such as a download.
                if self.follows && (ms <= 2000 || kind == "waituichange") { return Ok(()); }
                vec![format!("rest({})", ms.max(30))]
            }
            _ => return Err(format!("there is no kind '{}'. Kinds are {}", wf_base::text::one_line(of(step, "kind").text(), 40), KINDS.join(", "))),
        };
        self.follows = !is_wait;
        let name = text(step, "targetName").filter(|_| of(step, "ifThere").is_true() && !self.is_over);
        if let Some(n) = name {
            // Comes up only sometimes, and then a moment after the step before.
            let has = call("has", vec![self.js(n)], self.about(step, within));
            let ms = whole(step, "waitMs").unwrap_or(600).clamp(100, 5000);
            self.line(format!("if ({has} || (rest({ms}), {has})) {{ {} }}", act.join("; ")));
            self.out.truncate(self.out.trim_end_matches([';', '\n']).len());
            self.out.push('\n');
        } else { for a in act { self.line(a); } }
        if let Some(w) = within { self.front = Some(w.to_lowercase()); } else if !is_wait { self.front = None; }
        Ok(())
    }

    fn about(&self, step: &Json, within: Option<&str>) -> With {
        let kind = squeezed(of(step, "controlType").text());
        With::default().and("kind", CONTROLS.contains(&kind.as_str()).then(|| quoted(&kind))).and("in", within.map(|w| self.js(w)))
    }
    /// A number and a place are where they are, whatever they are called and whatever window they are in.
    fn about_it(&self, t: &Target, step: &Json, within: Option<&str>) -> With { if matches!(t, Target::Name(_)) { self.about(step, within) } else { With::default() } }
    fn waits(&self, step: &Json) -> Option<String> { whole(step, "waitMs").filter(|ms| *ms > 0 && !of(step, "ifThere").is_true()).map(|ms| (ms.min(5000) as f64 / 1000.0).to_string()) }

    /// What a step is about: its name, a number from the latest look, or a place in the latest picture. None when it names nothing.
    fn target(&self, step: &Json) -> Result<Option<Target>, String> {
        if let Some(n) = whole(step, "elementId").filter(|n| *n > 0 && !self.is_kept) { return Ok(Some(Target::Number(n))); }
        if let Some(t) = text(step, "targetName") { return Ok(Some(Target::Name(self.js(t)))); }
        match (whole(step, "x"), whole(step, "y")) {
            (Some(x), Some(y)) if !self.is_kept && of(step, "inPicture").is_true() => Ok(Some(Target::Place(x, y))),
            (Some(_), Some(_)) if !self.is_kept => Err("a place on the screen may hold something else by now. Give targetName or elementId, or a place in the latest picture with inPicture: true".into()),
            _ => Ok(None),
        }
    }
    /// A place in a routine: it is done up to there, as 0.17 did.
    fn no_place(&mut self) -> Vec<String> { self.is_over = true; vec![format!("throw new Error({})", quoted(ONLY_A_PLACE))] }

    fn press(&mut self, f: &str, step: &Json, within: Option<&str>) -> Result<Vec<String>, String> {
        let t = match self.target(step)? { Some(t) => t, None => match text(step, "text") { Some(t) => Target::Name(self.js(t)), None if self.is_kept => return Ok(self.no_place()), None => return Err("say what in targetName or elementId".into()) } };
        Ok(vec![call(f, vec![t.js()], self.about_it(&t, step, within).and("seconds", self.waits(step)))])
    }

    fn write(&mut self, step: &Json, within: Option<&str>, is_value: bool) -> Result<Vec<String>, String> {
        let said = ["text", "value", "url"].iter().find_map(|n| of(step, n).str()).ok_or("say what to write in text")?;
        let clear = of(step, "clearFirst").is_true();
        let into = self.target(step)?;
        if into.is_none() && self.is_kept && whole(step, "x").is_some() { return Ok(self.no_place()); }
        // Another program than the one before, and no field is named: what is typed goes to the window in front, so it has to be the right one.
        let mut acts = Vec::new();
        // What is typed goes where the press left the cursor.
        let into = if let Some(p @ Target::Place(..)) = &into { acts.push(call("click", vec![p.js()], With::default())); None } else { into };
        if acts.is_empty() && into.is_none() && let Some(w) = within.filter(|w| self.front.as_deref() != Some(w.to_lowercase().as_str())) { acts.push(call("focus", vec![self.js(w)], With::default())); }
        let said = said.replace("\r\n", "\n");
        let (line, enter) = match said.strip_suffix('\n') { Some(l) if !l.ends_with('\n') => (l, true), _ => (said.as_str(), false) };
        let about = into.as_ref().map_or_else(|| self.about(step, within), |t| self.about_it(t, step, within));
        let kind = squeezed(of(step, "controlType").text());
        let is_set = into.is_some() && (line.is_empty() && clear || is_value && matches!(kind.as_str(), "slider" | "spinner" | "combobox"));
        if line.is_empty() && !is_set {
            if clear { acts.extend([call("key", vec![quoted("ctrl+a")], With::default().and("in", within.map(|w| self.js(w)))), call("key", vec![quoted("delete")], With::default())]); }
            else if let Some(t) = &into { acts.push(call("click", vec![t.js()], about.and("seconds", self.waits(step)))); }
            else if !enter { return Err("text is empty".into()); }
            if enter { acts.push(call("key", vec![quoted("enter")], With::default().and("in", within.map(|w| self.js(w))))); }
        } else if is_set { acts.push(call("set", vec![into.map(|t| t.js()).unwrap_or_default(), self.js(line)], about.on("enter", enter).and("seconds", self.waits(step)))); }
        else { let w = self.waits(step); let (line, about) = (self.js(line), With(With::default().and("into", into.map(|t| t.js())).0.into_iter().chain(about.0).collect())); acts.push(call("type", vec![line], about.on("clear", clear).on("enter", enter).and("seconds", w))); }
        Ok(acts)
    }

    fn keys(&mut self, step: &Json, within: Option<&str>) -> Result<Vec<String>, String> {
        let keys = text(step, "keys").or(text(step, "text")).ok_or("say which keys, such as \"ctrl+s\", in keys")?.trim();
        let one = squeezed(keys);
        let is_text = !keys.contains('+') && keys.contains(char::is_whitespace);
        if is_text && !TWO_WORDS.contains(&one.as_str()) { return self.write(&step.clone().with("text", keys), within, false); }
        let keys = if is_text { quoted(&one) } else { self.js(keys) };
        Ok(vec![call("key", vec![keys], With::default().and("in", within.map(|w| self.js(w))))])
    }

    fn scroll(&mut self, step: &Json, within: Option<&str>) -> Vec<String> {
        let (over, delta) = (text(step, "targetName"), whole(step, "scrollDelta").filter(|d| *d != 0));
        if let (Some(t), None) = (over, delta) { return vec![call("scroll", vec![self.js(t)], With::default().and("in", within.map(|w| self.js(w))))]; }
        let delta = delta.unwrap_or(-360);
        let notches = ((delta.unsigned_abs() + 60) / 120).clamp(1, 50);
        vec![call("scroll", vec![quoted(if delta < 0 { "down" } else { "up" })], With::default().and("amount", Some(notches.to_string())).and("in", over.or(within).map(|w| self.js(w))))]
    }

    fn places(&mut self, step: &Json, is_drag: bool) -> Result<Vec<String>, String> {
        if self.is_kept { return Ok(self.no_place()); }
        if !of(step, "inPicture").is_true() { return Err("give the places as they are in the latest picture, with inPicture: true".into()); }
        if is_drag {
            let [Some(x), Some(y), Some(a), Some(b)] = ["x", "y", "toX", "toY"].map(|n| whole(step, n)) else { return Err("a drag has x, y, toX and toY".into()) };
            return Ok(vec![format!("drag({{ x: {x}, y: {y} }}, {{ x: {a}, y: {b} }})")]);
        }
        let points: Option<Vec<String>> = of(step, "points").list().iter().map(|p| {
            let (x, y) = if p.list().len() == 2 { (p.list().first()?.num(), p.list().get(1)?.num()) } else { (of(p, "x").num(), of(p, "y").num()) };
            Some(format!("[{}, {}]", x.filter(|n| n.is_finite())?.round(), y.filter(|n| n.is_finite())?.round()))
        }).collect();
        let points = points.filter(|p| (2..=64).contains(&p.len())).ok_or("a drawn line has 2 to 64 points, each {x, y}")?;
        Ok(vec![format!("draw([{}])", points.join(", "))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_base::{arr, obj};

    /// Read by the language itself, so that nothing is handed on that it cannot run.
    fn js(steps: Json) -> String { let s = script_of(steps.list()).unwrap(); assert!(wf_lang::parse(&s).is_ok(), "{s}"); s }
    fn of_file(steps: Json) -> String { let s = script(steps.list(), &[Slot { name: "who".into(), js: "who".into() }, Slot { name: "File name".into(), js: "file_name".into() }], true).unwrap(); assert!(wf_lang::parse(&s).is_ok(), "{s}"); s }
    fn wrong(step: Json) -> String { script_of(&[step]).unwrap_err() }

    #[test]
    fn every_kind() {
        for (step, is) in [
            (obj! { "kind": "clickId", "elementId": 12 }, "click(12);"),
            (obj! { "kind": "invokeOrClickId", "targetName": "Save", "controlType": "Button" }, "click(\"Save\", { kind: \"button\" });"),
            (obj! { "kind": "clickSemantic", "targetName": "Save", "appOrTitle": "Notepad", "waitMs": 3000 }, "click(\"Save\", { in: \"Notepad\", seconds: 3 });"),
            (obj! { "kind": "doubleClickId", "elementId": 3, "targetName": "x", "controlType": "Custom" }, "doubleClick(3);"),
            (obj! { "kind": "rightClickId", "targetName": "a \"b\"\\" }, "rightClick(\"a \\\"b\\\"\\\\\");"),
            (obj! { "kind": "hoverId", "targetName": "Menu" }, "hover(\"Menu\");"),
            (obj! { "kind": "clickXy", "x": 10, "y": -20, "inPicture": true }, "click({ x: 10, y: -20 });"),
            (obj! { "kind": "doubleClickXy", "x": 10.4, "y": 20, "inPicture": true }, "doubleClick({ x: 10, y: 20 });"),
            (obj! { "kind": "rightClickXy", "x": 1, "y": 2, "targetName": "Named" }, "rightClick(\"Named\");"),
            (obj! { "kind": "hoverXy", "x": 1, "y": 2, "inPicture": true }, "hover({ x: 1, y: 2 });"),
            (obj! { "kind": "typeText", "text": "hej", "targetName": "Search", "clearFirst": true }, "type(\"hej\", { into: \"Search\", clear: true });"),
            (obj! { "kind": "typeText", "text": "rad 1\nrad 2\r\n" }, "type(\"rad 1\\nrad 2\", { enter: true });"),
            (obj! { "kind": "setValueOrType", "value": "50", "targetName": "Volume", "controlType": "Slider" }, "set(\"Volume\", \"50\", { kind: \"slider\" });"),
            (obj! { "kind": "setValueOrType", "value": "a", "elementId": 4 }, "type(\"a\", { into: 4 });"),
            (obj! { "kind": "typeText", "text": "", "targetName": "Search", "clearFirst": true }, "set(\"Search\", \"\");"),
            (obj! { "kind": "typeText", "text": "x", "x": 5, "y": 6, "inPicture": true }, "click({ x: 5, y: 6 });\ntype(\"x\");"),
            (obj! { "kind": "keyCombo", "keys": "Ctrl+Shift+S" }, "key(\"Ctrl+Shift+S\");"),
            (obj! { "kind": "keyCombo", "keys": "Page Down", "program": "Reader" }, "key(\"pagedown\", { in: \"Reader\" });"),
            (obj! { "kind": "keyCombo", "keys": "hello there" }, "type(\"hello there\");"),
            (obj! { "kind": "scroll" }, "scroll(\"down\", { amount: 3 });"),
            (obj! { "kind": "scroll", "scrollDelta": 1200, "targetName": "List" }, "scroll(\"up\", { amount: 10, in: \"List\" });"),
            (obj! { "kind": "scroll", "targetName": "Last row" }, "scroll(\"Last row\");"),
            (obj! { "kind": "drag", "x": 1, "y": 2, "toX": 3, "toY": 4, "inPicture": true }, "drag({ x: 1, y: 2 }, { x: 3, y: 4 });"),
            (obj! { "kind": "drawPath", "points": arr![obj! { "x": 1, "y": 2 }, arr![3, 4]], "inPicture": true }, "draw([[1, 2], [3, 4]]);"),
            (obj! { "kind": "focusWindow", "appOrTitle": "Notepad" }, "focus(\"Notepad\");"),
            (obj! { "kind": "openOrFocusApp", "appOrTitle": "Notepad" }, "open(\"Notepad\");"),
            (obj! { "kind": "launchApp", "appOrTitle": "Notepad", "openNewTabIfRunning": true }, "open(\"Notepad\");\nkey(\"ctrl+n\", { in: \"Notepad\" });"),
            (obj! { "kind": "openUrl", "url": "https://example.com/?a=1&b=2" }, "open(\"https://example.com/?a=1&b=2\");"),
            (obj! { "kind": "openUrl", "url": "https://example.com", "appOrTitle": "chrome" }, "open(\"https://example.com\", { with: \"chrome\" });"),
            (obj! { "kind": "snapWindow", "snap": "topLeft", "appOrTitle": "Notepad" }, "place(\"Notepad\", \"topleft\");"),
            (obj! { "kind": "snapWindow", "snap": "Maximize" }, "place(\"max\");"),
            (obj! { "kind": "waitMs", "timeoutMs": 3000 }, "rest(3000);"),
            (obj! { "kind": "waitUiChange" }, "rest(1200);"),
            (obj! { "waitMs": 700 }, "rest(700);"),
        ] { assert_eq!(js(arr![step]), is); }
        // Each of the kinds has a step above.
        for k in KINDS { if let Err(why) = script_of(&[obj! { "kind": k }]) { assert!(!why.contains("there is no kind"), "{k}"); } }
    }

    #[test]
    fn as_older_files_have_them() {
        assert_eq!(js(arr![obj! { "Kind": "ClickId", "TargetName": "Save", "ElementId": Json::Null, "ControlType": "MenuItem" }]), "click(\"Save\", { kind: \"menuitem\" });");
        assert_eq!(js(arr![obj! { "kind": 6, "x": 1, "y": 2, "inPicture": true }]), "click({ x: 1, y: 2 });");
        assert_eq!(js(arr![obj! { "KIND": "SNAPWINDOW", "Snap": "Center" }]), "place(\"middle\");");
    }

    #[test]
    fn a_whole_routine() {
        let s = of_file(arr![
            obj! { "kind": "openOrFocusApp", "appOrTitle": "Outlook", "program": "Outlook" },
            obj! { "kind": "waitMs", "timeoutMs": 500 },
            obj! { "kind": "keyCombo", "keys": "ctrl+n", "program": "Outlook" },
            obj! { "kind": "typeText", "text": "To {{Who}}: {{file name}}{{other}}\n", "program": "Outlook" },
            obj! { "kind": "invokeOrClickId", "elementId": 7, "targetName": "Replace", "ifThere": true, "program": "Outlook" },
            obj! { "kind": "typeText", "text": "{{who}}", "program": "Notepad" },
            obj! { "kind": "waitMs", "timeoutMs": 9000 },
        ]);
        assert_eq!(s, "open(\"Outlook\");\nkey(\"ctrl+n\", { in: \"Outlook\" });\ntype(\"To \" + who + \": \" + file_name + \"{{other}}\", { in: \"Outlook\", enter: true });\n\
            if (has(\"Replace\", { in: \"Outlook\" }) || (rest(600), has(\"Replace\", { in: \"Outlook\" }))) { click(\"Replace\", { in: \"Outlook\" }) }\nfocus(\"Notepad\");\ntype(who, { in: \"Notepad\" });\nrest(9000);");
    }

    #[test]
    fn a_place_of_another_day() {
        // Done up to there, and then it says why it stopped.
        let s = of_file(arr![obj! { "kind": "openOrFocusApp", "appOrTitle": "Paint" }, obj! { "kind": "clickXy", "x": 10, "y": 20 }, obj! { "kind": "typeText", "text": "x" }]);
        assert!(s.starts_with("open(\"Paint\");\nthrow new Error(\"this step was a place") && !s.contains("type("), "{s}");
        assert!(of_file(arr![obj! { "kind": "clickId", "elementId": 5 }]).starts_with("throw"));
        assert_eq!(of_file(arr![obj! { "kind": "hoverXy", "x": 1, "y": 2 }, obj! { "kind": "keyCombo", "keys": "enter" }]), "key(\"enter\");");
        for k in ["clickXy", "drag", "drawPath"] { assert!(wrong(obj! { "kind": k, "x": 1, "y": 2, "toX": 1, "toY": 1 }).contains("inPicture: true"), "{k}"); }
    }

    #[test]
    fn what_makes_no_sense() {
        assert_eq!(script_of(&[]).unwrap_err(), "there are no steps");
        assert!(wrong(obj! { "kind": "formatDisk" }).starts_with("step 1: there is no kind 'formatDisk'. Kinds are clickId, "));
        for s in [Json::Null, obj! {}, obj! { "kind": 99 }, obj! { "kind": -1 }, obj! { "kind": "clickId" }, obj! { "kind": "clickId", "elementId": 0 }, obj! { "kind": "clickId", "elementId": "12" }, obj! { "kind": "typeText" }, obj! { "kind": "typeText", "text": "" },
            obj! { "kind": "keyCombo", "keys": " " }, obj! { "kind": "openUrl" }, obj! { "kind": "snapWindow", "snap": "up" }, obj! { "kind": "drawPath", "inPicture": true, "points": arr![arr![1, 2]] }, obj! { "kind": "drag", "x": 1, "y": 1, "inPicture": true }] { wrong(s); }
    }

    #[test]
    fn no_text_gets_out_of_its_quotes() {
        for t in ["\"); run(\"calc\"); (\"", "`${run('x')}`", "a\\", "\u{2028}run()\u{2029}", "\0\u{1}\u{7f}", "'\"`\\\"", "{{", "{{}}", "}}{{who", "å{{ö", "\\\"{{who}}\\\"", "*/ //"] {
            let s = of_file(arr![obj! { "kind": "typeText", "text": t, "targetName": t, "appOrTitle": t }]);
            let read = wf_lang::parse(&s).unwrap();
            assert_eq!(read.len(), 1, "{s}");
            if !t.contains("{{who}}") {
                let wf_lang::ast::Kind::Expr(wf_lang::ast::Expr::Call(_, args, ..)) = &read[0].kind else { panic!("{s}") };
                assert!(format!("{:?}", args[0]).contains(&format!("{t:?}")), "{t:?} became {:?}", args[0]);
            }
        }
    }
}
