// Made-up content for pictures and tests, included by whoever needs it after `use wf_ui::*` (or `use crate::*`). Nobody in it is real.

pub fn t(x: &str) -> String { x.to_string() }
pub fn b(id: &str, text: &str, is_first: bool) -> Button { Button { id: t(id), text: t(text), is_first } }
pub fn labels() -> Labels { Labels { stop: t("Stop"), close: t("Close"), copy: t("Copy"), copied: t("Copied"), write_instead: t("Type instead"), send: t("Send"), find: t("Search settings"), nothing: t("Nothing was found"), press_keys: t("Press the keys you want") } }

pub const WEEK: &str = "You have **three things** this week:\n\n- **Tuesday 10:00** Dentist, 4 Market Street\n- **Wednesday 13:30** Meeting about the [autumn plan](https://example.com/plan)\n- **Friday** The rent is due\n\nThe dentist and the *school meeting* are on the same day, so you may want to move one.";
pub const SPENT: &str = "## Spent by month\n\n| Month | Food | Travel | In all |\n|---|---|---|---|\n| September | 4 210 | 890 | 5 100 |\n| October | 3 980 | 2 340 | 6 320 |\n| November | 4 455 | 410 | 4 865 |\n\nOctober was the highest because of the train tickets. To see it yourself:\n\n```\n=SUM(B2:B31)\n```\n\n1. Open the sheet *Budget*\n2. Press the last cell";
pub fn mild() -> Question { Question { title: t("Delete 3 files?"), about: vec![t("Old budget.xlsx"), t("Notes from March.docx"), t("IMG_2041.jpg")], note: t("They go to the Recycle Bin, and you can have them back."), yes: b("mild-yes", "Delete them", false), no: b("mild-no", "Cancel", false), hint: t("Say “yes” or “no”"), more: vec![b("all", "Yes to all", false)], ..Default::default() } }
pub fn serious() -> Question { Question { title: t("Send this e-mail?"), about: vec![t("anna.berg@example.com"), t("Rent for January"), t("Hi Anna, the rent for January is paid. All the best")], note: t("It is sent at once, and cannot be called back."), yes: b("serious-yes", "Send it", false), no: b("serious-no", "Cancel", false), hint: t("Say “Yes, 47”"), is_serious: true, ..Default::default() } }
pub fn exact() -> Question { Question { title: t("Run this command?"), about: vec![t("Remove-Item C:\\Temp\\old-builds -Recurse -Force")], note: t("What it deletes does not go to the Recycle Bin."), yes: b("exact-yes", "Run it", false), no: b("exact-no", "Cancel", false), hint: t("Say “Yes, 82”"), is_exact: true, is_serious: true, ..Default::default() } }
pub fn working() -> Face { Face::Working { doing: t("Changing the date"), done: vec![Step { text: t("Opened Documents"), sign: Sign::Done }, Step { text: t("Found “Letter to the landlord”"), sign: Sign::Done }], remark: t("There are two letters with that name. I take the one from last week."), whose_turn: t("Working in the background. Keep using your computer.") } }
pub fn line(sign: Sign, text: &str, button: Option<Button>) -> Face { Face::Line { sign, text: t(text), button, seconds: 0.0 } }

pub fn faces() -> Vec<(&'static str, Face)> {
    vec![
        ("listening", Face::Listening { text: t(""), sure: 0, hint: t("Listening") }),
        ("hearing", Face::Listening { text: t("open the letter to the landlord and change"), sure: 31, hint: t("Listening") }),
        ("working", Face::Working { doing: t("Opening the letter to the landlord"), done: vec![], remark: t(""), whose_turn: t("") }),
        ("working-more", working()),
        ("done", line(Sign::Done, "Opened Paint", None)),
        ("unsure", line(Sign::Unsure, "Pressed “Save”, but I could not see it happen", None)),
        ("trouble", line(Sign::Trouble, "Windfall cannot hear you. Windows is not letting apps use the microphone.", Some(b("on", "Turn it on", true)))),
        ("undone", line(Sign::Undone, "Put back: 3 files", None)),
        ("answer", Face::Card(Card { title: t("What is on this week?"), text: t(WEEK), buttons: vec![b("move", "Move the meeting", false)], ..Default::default() })),
        ("table", Face::Card(Card { title: t("How much did we spend in autumn?"), text: t(SPENT), reply: Some(t("Reply")), ..Default::default() })),
        ("picture", Face::Card(Card { title: t("What is this place?"), text: t("A valley at sunset, most likely in the north: birches below, and the light is low."), picture: Some(valley()), ..Default::default() })),
        ("languages", Face::Card(Card { title: t("Welcome"), text: t("Windfall is ready, in **English**. Say what you want done, or press the leaf."), buttons: vec![b("languages", "Change languages", false)], seconds: f32::INFINITY, ..Default::default() })),
        ("ask", Face::Question(mild())),
        ("ask-serious", Face::Question(serious())),
        ("ask-exact", Face::Question(exact())),
        ("stopped", Face::Line { sign: Sign::Paused, text: t("Stopped"), button: Some(b("go", "Resume", true)), seconds: f32::INFINITY }),
    ]
}

/// A picture that was never taken: hills one behind the other, as a bitmap.
pub fn valley() -> Vec<u8> {
    let (w, h) = (640usize, 360usize);
    let mut b = Vec::with_capacity(54 + w * h * 4);
    b.extend(b"BM");
    for v in [(54 + w * h * 4) as u32, 0, 54, 40, w as u32, h as u32, 1 | 32 << 16, 0, (w * h * 4) as u32, 0, 0, 0, 0] { b.extend(v.to_le_bytes()); }
    for y in (0..h).rev() {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let sun = (1.0 - ((u - 0.68).powi(2) * 3.0 + (v - 0.42).powi(2) * 2.0).sqrt() * 1.6).clamp(0.0, 1.0);
            let mut c = [214.0 + 40.0 * sun, 178.0 + 52.0 * sun, 172.0 + 6.0 * sun].map(|c: f32| c - 46.0 * (0.5 - v).max(0.0));
            for i in 0..4 {
                let f = i as f32;
                let top = 0.5 + 0.11 * f + 0.06 * ((u * (5.0 + 2.0 * f) + f * 1.9).sin() + 0.5 * (u * (13.0 - f) + f).sin());
                if v > top { let d = 1.0 - f * 0.23; c = [70.0 + 96.0 * d, 82.0 + 72.0 * d, 88.0 + 78.0 * d].map(|c| c - 26.0 * f * 0.6 - (v - top) * 40.0); }
            }
            b.extend([c[2], c[1], c[0], 255.0].map(|c| c.clamp(0.0, 255.0) as u8));
        }
    }
    b
}

pub fn panes() -> Vec<Pane> {
    let row = |id: &str, title: &str, note: &str, control: Control| Row { id: t(id), title: t(title), note: t(note), control, ..Default::default() };
    let more = |r: Row| Row { under: t("More settings"), ..r };
    let choice = |all: &[(&str, &str)], chosen: &str| Control::Choice { options: all.iter().map(|(i, x)| (t(i), t(x))).collect(), chosen: t(chosen) };
    let item = |id: &str, when: &str, sign: Sign, title: &str, note: &str| Item { id: t(id), title: t(title), when: t(when), sign, note: t(note), ..Default::default() };
    let pick = |id: &str, title: &str, note: &str, on: bool| Pick { id: t(id), title: t(title), note: t(note), on };
    vec![
        Pane { id: t("general"), title: t("Settings"), glyph: Some('\u{E713}'), rows: vec![
            Row { is_new: true, ..row("update", "Windfall 0.18.1 is here", "It takes a few seconds, and is done by itself while you are away.", Control::Buttons(vec![b("update", "Update", true)])) },
            row("wake", "Wake phrase", "Say it and Windfall listens. Any words you like.", Control::Text { value: t("hey windfall"), hint: t("Any words") }),
            row("keys", "Shortcut", "Press to start and end listening. Press twice to type instead.", Control::Keys(t("Ctrl+Space"))),
            row("ask", "Ask me first", "Asks before it sends, pays, deletes, installs or runs a command.", choice(&[("risky", "Before risky steps"), ("serious", "Only the serious ones"), ("never", "Do nothing, just tell")], "risky")),
            row("aloud", "Read answers aloud", "In a natural voice, in the language they are in.", Control::Switch(true)),
            row("start", "Start with Windows", "So that it is there when you call it.", Control::Switch(true)),
            row("languages", "Languages", "The ones you speak and write in.", Control::Many { options: vec![pick("en", "English", "English", true), pick("sv", "Swedish", "Svenska", true), pick("da", "Danish", "Dansk", false)], find: "Find a language".into() }),
            more(row("leaf", "Always show the leaf", "Press it to talk.", Control::Switch(false))),
            more(row("quiet", "Stop listening when quiet for", "You can also say “that's all”.", choice(&[("10", "10 seconds"), ("30", "30 seconds"), ("60", "1 minute")], "30"))),
            more(row("size", "Room for pictures", "Taken while it works, and deleted after a week.", Control::Progress(0.4))),
        ] },
        Pane { id: t("activity"), title: t("Activity"), glyph: Some('\u{E81C}'), rows: vec![
            row("today", "Today", "", Control::Items(vec![
                item("1", "14:02", Sign::Done, "Opened Paint", "“open paint”"),
                Item { buttons: vec![b("undo", "Undo", false)], more: t("January.docx\nFebruary.docx\nand ten more"), ..item("2", "13:40", Sign::Done, "Moved 12 files to Letters", "You said yes") },
                Item { buttons: vec![b("again", "Try again", false)], ..item("3", "11:15", Sign::Trouble, "Could not reach the page", "example.com did not answer") },
                item("4", "09:30", Sign::Unsure, "Pressed “Save” in the calendar", "I could not see it happen"),
            ])),
            row("yesterday", "Yesterday", "", Control::Items(vec![
                item("5", "17:55", Sign::Undone, "Put back: 3 files", "“undo that”"),
                Item { more: t("The capital of Peru is Lima, with about 10 million people."), ..item("6", "16:20", Sign::None, "What is the capital of Peru?", "Answered") },
            ])),
        ] },
        Pane { id: t("routines"), title: t("Routines"), glyph: Some('\u{E8EE}'), rows: vec![
            row("morning", "Good morning", "Opens mail and calendar, and reads what is on today.", Control::Switch(true)),
            row("bills", "Bills to their folder", "When a file with “invoice” in its name is downloaded, it is moved to Bills.", Control::Switch(true)),
            row("night", "Night light at 21", "Every day.", Control::Switch(false)),
            row("add", "Make a new one", "Or say “every Friday, …”.", Control::Buttons(vec![b("record", "Show it how", false), b("add", "Describe it", true)])),
        ] },
        Pane { id: t("memory"), title: t("Memory"), glyph: Some('\u{E8F1}'), rows: vec![
            row("keep", "Remember what I tell it", "Kept on this computer only.", Control::Switch(true)),
            row("facts", "What it knows", "", Control::Items(vec![
                Item { buttons: vec![b("forget", "Forget", false)], ..item("7", "", Sign::None, "Letters are kept in Documents, Letters", "Said on 3 December") },
                Item { buttons: vec![b("forget", "Forget", false)], ..item("8", "", Sign::None, "“The usual playlist” is Calm Mornings", "Noticed after four times") },
            ])),
        ] },
        Pane { id: t("later"), title: t("Coming up"), glyph: Some('\u{E823}'), rows: vec![row("next", "Later today", "", Control::Items(vec![
            Item { buttons: vec![b("cancel", "Cancel", false)], ..item("9", "17:00", Sign::Time, "Remind you to call the plumber", "Said at 09:12") },
            Item { buttons: vec![b("cancel", "Cancel", false)], ..item("10", "21:00", Sign::Time, "Turn on night light", "Every day") },
        ]))] },
        Pane { id: t("apps"), title: t("Other apps"), glyph: Some('\u{E71D}'), rows: vec![
            row("one", "Example Assistant", "May ask Windfall to do things on this computer.", Control::Switch(true)),
            row("two", "Another program", "Has never asked.", Control::Switch(false)),
        ] },
    ]
}
pub fn setup(progress: Option<f32>, trouble: Option<&str>) -> Setup {
    let p = |id: &str, x: &str, n: &str, on: bool| Pick { id: t(id), title: t(x), note: t(n), on };
    Setup { title: t("Windfall"), text: t("Say what you want done, and it is done on your computer. Your voice never leaves it."), total: t(if progress.is_some() { "Fetching the languages, 41 of 118 MB" } else { "118 MB will be fetched" }), button: b("install", "Install", true), progress, trouble: trouble.map(t), find: t("Find another language"),
        languages: vec![p("sv", "Swedish", "Svenska", true), p("en", "English", "English", true), p("da", "Danish", "Dansk", false), p("nl", "Dutch", "Nederlands", false), p("fi", "Finnish", "Suomi", false), p("fr", "French", "Français", false), p("de", "German", "Deutsch", false), p("no", "Norwegian", "Norsk", false)] }
}
pub fn setups() -> Vec<(&'static str, Setup)> { vec![("setup", setup(None, None)), ("setup-going", setup(Some(0.35), None)), ("setup-trouble", setup(None, Some("The internet went away. What has been fetched is kept, so it goes on from there.")))] }
pub fn tray() -> Vec<TrayItem> {
    let i = |id: &str, x: &str| TrayItem { id: t(id), text: t(x), ..Default::default() };
    vec![
        i("talk", "Start listening"), i("write", "Type instead"), TrayItem::default(),
        TrayItem { under: vec![TrayItem { ticked: Some(true), ..i("risky", "Before risky steps") }, TrayItem { ticked: Some(false), ..i("serious", "Only the serious ones") }], ..i("ask", "Ask me first") },
        TrayItem { ticked: Some(true), ..i("aloud", "Read answers aloud") }, i("window", "Settings and activity"), TrayItem::default(), i("end", "Quit"),
    ]
}
