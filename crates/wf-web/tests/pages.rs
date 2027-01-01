//! The whole way, with the browser that is on this computer: without a window, with a profile of the tests' own and pages of our own.
//! Without Edge or Chrome there is nothing to test, and they say so.
mod site;
use site::{Site, scratch};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use wf_web::{Asks, Click, Done, Item, Look, Page, Private, Told, Web};

struct All { web: Web, site: Site }
fn all() -> &'static All {
    static ALL: OnceLock<All> = OnceLock::new();
    ALL.get_or_init(|| {
        let web = Web::new(&scratch("profile"));
        let to = scratch("downloads");
        let _ = std::fs::remove_dir_all(&to);
        web.set_downloads(&to);
        web.set_private(Private { titles: vec!["my diary".into()], fields: vec!["club number".into()] });
        All { web, site: Site::start() }
    })
}
fn stop() -> Stop { Stop::new() }
/// One after another: each is a program of its own, and the computer has other things to do.
fn open(page: &str) -> Page { static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); let a = all(); let _one = ONE.lock().unwrap_or_else(|e| e.into_inner()); a.web.open(&a.site.at(page), &stop()).unwrap_or_else(|e| panic!("{page}: {e}")) }
fn see(p: &Page) -> String { p.look(&stop()).unwrap().told(20_000) }
#[track_caller]
fn find(p: &Page, name: &str) -> Item { p.find(name, &Look::default(), &stop()).unwrap_or_else(|e| panic!("{e}")) }
#[track_caller]
fn click(p: &Page, name: &str) -> Done { p.click(&find(p, name), &Click::default(), &stop()).unwrap_or_else(|e| panic!("{name}: {e}")) }
#[track_caller]
fn set(p: &Page, name: &str, value: &str) -> Done { p.set(&find(p, name), value, false, &stop()).unwrap_or_else(|e| panic!("{name}: {e}")) }
/// What stands somewhere: `#o`.
#[track_caller]
fn says(p: &Page, css: &str) -> String { find(p, css).name }

#[test]
fn a_page_is_told_as_it_is_seen() {
    let p = open("basic.html");
    let s = see(&p);
    for a in ["\"A shop of ours\" at http://s", "screen 1 of 4", "# Basket\n", "You have 3 things. See the [", "] Link \"rules\" for returns.", "Milk | 14,90 kr | [", "] Button \"Remove\"", "Field \"Search the shop\": empty", "Field \"Your name\": empty (needed)", "Field \"Town\": \"Lund\"", "Checkbox \"Send news\" (on)", "Button \"Pay\" (off)", "Button \"Close the list\"", "Button \"Settings\"", "Button \"More\" (folded)", "Button \"A card that is pressed\"", "(picture: A red cow)", "Button \"Far down\""] { assert!(s.contains(a), "{a} is not in\n{s}"); }
    for a in ["not shown", "Skip to"] { assert!(!s.contains(a), "{a} is in\n{s}"); }
    // The same numbers another time, and also when the page has changed.
    let n = find(&p, "Town").n;
    click(&p, "Bread > Remove");
    assert_eq!((find(&p, "Town").n, find(&p, &format!("[{n}]")).name.as_str()), (n, "Town"));
    // "Remove" stands only by the milk now.
    let d = click(&p, "Remove");
    assert!(d.seen == Some(true) && d.change.contains("gone") && !see(&p).contains("14,90"), "{d}");
}
#[test]
fn names_that_fit_two_are_an_error() {
    let p = open("basic.html");
    let e = p.find("Remove", &Look::default(), &stop()).unwrap_err();
    assert!(e.contains("2 things") && e.contains("Milk") && e.contains("Bread"), "{e}");
    assert!(p.find("Remove", &Look { nth: Some(2), ..Default::default() }, &stop()).unwrap().around.contains("Bread"));
    assert!(p.find("Remove", &Look { inside: Some("Bread"), ..Default::default() }, &stop()).unwrap().around.contains("Bread"));
    assert_eq!(p.find_all("Remove", &Look::default(), &stop()).unwrap().len(), 2);
    let e = p.find("Serch", &Look::default(), &stop()).unwrap_err();
    assert!(e.contains("There is no \"Serch\"") && e.contains("Search"), "{e}");
    assert!(p.find("own", &Look { patience: Some(Duration::ZERO), ..Default::default() }, &stop()).is_err());
    assert_eq!((find(&p, "#q").name.as_str(), find(&p, "Search the").name.as_str(), p.find("Search", &Look { kind: Some("button"), ..Default::default() }, &stop()).unwrap().sends), ("Search the shop", "Search the shop", None));
    assert_eq!(find(&p, "Search the shop").sends.as_deref(), Some("Search"));
}
#[test]
fn a_form_is_filled_in_and_says_what_it_lacks() {
    let p = open("basic.html");
    let i = find(&p, "Search the shop");
    let d = p.set(&i, "oat milk", true, &stop()).unwrap();
    assert!(d.change.contains("Your name") && d.change.contains("was not taken"), "{d}");
    set(&p, "Your name", "Anna");
    let d = p.click(&p.find("Search", &Look { kind: Some("button"), ..Default::default() }, &stop()).unwrap(), &Click::default(), &stop()).unwrap();
    assert!(d.change.contains("Sent: oat milk"), "{d}");
    assert!(click(&p, "Far down").seen == Some(true) && says(&p, "#sent") == "far pressed");
    let d = click(&p, "Settings");
    assert!(d.seen == Some(false) && d.change.contains("Nothing on the page has changed"), "{d}");
    assert!(p.click(&find(&p, "Pay"), &Click::default(), &stop()).unwrap_err().contains("switched off"));
}
#[test]
fn frames_of_all_kinds() {
    let p = open("frames.html");
    // Parts from other sites are programs of their own, and those take their time on a busy computer.
    for a in ["Text of deep", "Text of third"] { assert!(p.wait_for(a, false, Duration::from_secs(20), &stop()).unwrap(), "{a}"); }
    let s = see(&p);
    for a in ["Text of same", "In srcdoc", "Nest text", "Text of third", "Text of deep", "After all"] { assert!(s.contains(a), "{a} is not in\n{s}"); }
    let at = |a: &str| s.find(a).unwrap();
    assert!(at("Outside") < at("Text of same") && at("Text of same") < at("In srcdoc") && at("Before the others") < at("Nest text") && at("Nest text") < at("Text of deep") && at("Text of deep") < at("Text of third") && at("Text of third") < at("After all"), "{s}");
    for (b, after) in [("Button same", "Pressed same an answer"), ("Doc button", "Doc pressed"), ("Nest button", "Nest pressed"), ("Button third", "Pressed third an answer"), ("Button deep", "Pressed deep an answer")] { let d = click(&p, b); assert!(d.seen == Some(true) && d.change.contains(after), "{b}: {d}"); }
    let d = set(&p, "Nest field", "words");
    assert!(d.seen == Some(true) && d.change.contains("has words"), "{d}");
}
#[test]
fn shadow_roots_open_and_closed() {
    let p = open("shadow.html");
    let s = see(&p);
    for a in ["Open: slotted words", "Button \"Open button\"", "Field \"Deep field\"", "Closed words", "Button \"Closed button\"", "Button \"Div button\""] { assert!(s.contains(a), "{a} is not in\n{s}"); }
    for (b, after) in [("Open button", "Open pressed"), ("Closed button", "Closed pressed"), ("Div button", "Div pressed")] { let d = click(&p, b); assert!(d.change.contains(after), "{b}: {d}"); }
    let d = set(&p, "Deep field", "åäö");
    assert!(d.change.contains("deep has åäö"), "{d}");
}
#[test]
fn what_comes_late_is_waited_for() {
    let p = open("late.html");
    let d = click(&p, "Go on");
    assert!(d.change.contains("went on"), "{d}");
    let d = click(&p, "Fetch it");
    assert!(d.change.contains("Got an answer and an answer"), "{d}");
    let d = click(&p, "Timer");
    assert!(d.change.contains("timer done"), "{d}");
    let d = click(&p, "Late one");
    assert!(d.change.contains("late pressed"), "{d}");
    let p = open("late.html");
    assert!(p.wait_for("Late one", false, Duration::from_secs(5), &stop()).unwrap());
    let t = Instant::now();
    assert!(!p.wait_for("No such", false, Duration::from_millis(300), &stop()).unwrap() && t.elapsed() < Duration::from_millis(900));
}
#[test]
fn what_never_ends_is_not_waited_for() {
    let p = open("endless.html");
    let t = Instant::now();
    let d = click(&p, "Press");
    assert!(d.change.contains("pressed"), "{d}");
    // The first time it is not known that this one never answers; the second time it is.
    let first = t.elapsed();
    std::thread::sleep(Duration::from_millis(200));
    let t = Instant::now();
    click(&p, "Press");
    assert!(first < Duration::from_secs(9) && t.elapsed() < Duration::from_millis(3600), "{first:?} {:?}", t.elapsed());
}
#[test]
fn layers_that_lie_over() {
    let p = open("layers.html");
    let t = p.look(&stop()).unwrap();
    assert_eq!((t.asks, t.layer.clone()), (Some(Asks::Cookies), None), "{}", t.told(9000));
    assert!(click(&p, "Under the bar").change.contains("under the bar pressed"));
    assert!(click(&p, "Low one").change.contains("low pressed"));
    let d = click(&p, "Open a dialog");
    assert!(d.now.layer.is_some() && d.change.contains("Buy it for 100 kr?") && !d.now.told(9000).contains("Low one"), "{d}");
    let buy = find(&p, "Buy");
    assert!(buy.around.contains("Buy it for 100 kr?"), "{}", buy.around);
    // What lies under it cannot be reached, and it is said why.
    let e = p.find("Low one", &Look { patience: Some(Duration::ZERO), ..Default::default() }, &stop()).unwrap_err();
    assert!(e.contains("layer") && e.contains("Buy"), "{e}");
    assert!(click(&p, "Cancel").change.contains("Cancel chosen"));
    let d = click(&p, "Open a real one");
    assert!(d.now.layer.as_deref() == Some("Real dialog") && d.change.contains("Really delete the order?"), "{d}");
    assert!(click(&p, "No").now.layer.is_none());
    assert!(click(&p, "Accept all").now.asks.is_none());
    assert!(click(&p, "Toast").change.contains("Saved it"));
}
#[test]
fn a_list_that_only_holds_what_is_seen() {
    let p = open("virtual.html");
    let s = see(&p);
    assert!(s.contains("Call 3") && s.contains("Pane \"All people\"") && s.contains("scrolls down"), "{s}");
    let d = p.scroll(Some(&find(&p, "All people")), 10.0, &stop()).unwrap();
    assert!(d.seen == Some(true) && d.change.contains("Call 11"), "{d}");
    assert!(click(&p, "Call 115").change.contains("called 115"));
    let d = p.scroll(Some(&find(&p, "All people")), 1000.0, &stop()).unwrap();
    assert!(d.now.told(9000).contains("Call 9999"), "{d}");
    let d = p.scroll(Some(&find(&p, "All people")), 1.0, &stop()).unwrap();
    assert!(d.seen == Some(false) && d.what.contains("nothing further"), "{d}");
}
#[test]
fn an_app_that_draws_itself_anew() {
    let p = open("spa.html");
    let up = find(&p, "Up");
    for n in 1..4 { let d = p.click(&up, &Click::default(), &stop()).unwrap(); assert!(d.change.contains(&format!("Count is {n}")), "{d}"); }
    let d = click(&p, "Orders");
    assert!(d.change.contains("View orders") && d.change.contains("Order 8") && p.address().ends_with("v=orders"), "{d}");
    assert!(p.find("Cancel it", &Look::default(), &stop()).unwrap_err().contains("3 things"));
    let eight = find(&p, "Order 8 > Cancel it");
    let d = p.click(&eight, &Click::default(), &stop()).unwrap();
    assert!(d.change.contains("Order 8") && d.now.told(9000).contains("Order 9") && !d.now.told(9000).contains("Order 8"), "{d}");
    // The one that was meant is gone, and none of the others is taken for it.
    assert!(p.click(&eight, &Click::default(), &stop()).unwrap_err().contains("no longer there"));
    p.back(&stop()).unwrap();
    assert!(see(&p).contains("View home"), "{}", see(&p));
}
#[test]
fn boxes_are_read_and_answered() {
    let p = open("boxes.html");
    let d = click(&p, "Alert");
    assert!(d.change.contains("The page said: \"Hello there\"") && d.change.contains("after alert"), "{d}");
    for (answer, after) in [("OK", "deleted"), ("Cancel", "kept")] {
        let d = click(&p, "Confirm");
        assert!(d.now.asks == Some(Asks::Box) && d.change.contains("Delete all 5 files?"), "{d}");
        assert_eq!(find(&p, answer).around, "Delete all 5 files?");
        assert!(click(&p, answer).change.contains(after));
    }
    click(&p, "Prompt");
    assert_eq!(find(&p, "Answer").value.as_deref(), Some("old"));
    set(&p, "Answer", "new one");
    let d = click(&p, "OK");
    assert!(d.change.contains("named new one"), "{d}");
    click(&p, "Prompt");
    assert!(p.key("Escape", &stop()).unwrap().change.contains("named null"));
    click(&p, "Arm");
    assert!(click(&p, "Leave").now.title == "A shop of ours");
}
#[test]
fn new_tabs_belong_to_the_page() {
    let p = open("tabs.html");
    for link in ["In a new tab", "Without opener"] {
        let d = click(&p, link);
        assert!(d.now.is_new_tab && d.now.title == "A shop of ours", "{link}: {d}");
        p.back(&stop()).unwrap();
        assert_eq!(p.look(&stop()).unwrap().title, "Tabs");
    }
    let d = click(&p, "Popup");
    assert!(d.change.contains("Written by hand"), "{d}");
    let d = click(&p, "Choose");
    assert!(d.now.title == "Tabs" && d.now.told(9000).contains("child chose"), "{d}");
}
/// What one page is allowed is not allowed to another, and what comes to one has not happened in another.
#[test]
fn files_of_one_are_not_of_another() {
    let (greedy, calm) = (open("files.html"), open("basic.html"));
    click(&greedy, "Go on and on");
    let refused = |k: &Told| k.notes.iter().any(|n| n.contains("by itself"));
    assert!(Stop::new().until(Duration::from_secs(20), || refused(&greedy.look(&stop()).unwrap()).then_some(())).is_some());
    let had = greedy.downloads().len();
    assert!((1..=8).contains(&had), "{had}");
    let d = click(&calm, "Settings");
    assert!(d.seen == Some(false) && !refused(&d.now), "{d}");
    std::thread::sleep(Duration::from_millis(600));
    let k = greedy.look(&stop()).unwrap();
    assert!(refused(&k) && k.notes.iter().any(|n| n.starts_with("And so with")) && k.notes.len() < 6 && greedy.downloads().len() == had && calm.downloads().is_empty(), "{:?}", k.notes);
}
#[test]
fn files_come_and_go() {
    let p = open("files.html");
    let d = click(&p, "Get the report");
    let got = p.downloads();
    assert!(d.change.contains("has been saved") && got.len() == 1 && got[0].ends_with("report.csv") && std::fs::metadata(&got[0]).unwrap().len() == 8000, "{d} {got:?}");
    let d = click(&p, "Get the report");
    assert!(p.downloads().len() == 2 && p.downloads()[1].ends_with("report (1).csv"), "{d}");
    assert!(click(&p, "Save the page").change.contains("page.txt"));
    let d = click(&p, "Make a file");
    assert!(d.change.contains("blob å.txt"), "{d}");
    let files: Vec<PathBuf> = ["a.txt", "b å.txt"].iter().map(|n| { let f = scratch("up").join(n); std::fs::write(&f, "12345").unwrap(); f }).collect();
    let d = p.upload(&find(&p, "Your picture"), &files[..1], &stop()).unwrap();
    assert!(d.change.contains("one: a.txt 5"), "{d}");
    let d = p.upload(&find(&p, "Choose files"), &files, &stop()).unwrap();
    assert!(d.change.contains("many: a.txt,b å.txt"), "{d}");
    assert!(p.upload(&find(&p, "Your picture"), &files, &stop()).unwrap_err().contains("one file"));
    assert!(p.upload(&find(&p, "Your picture"), &["C:/no/such.txt".into()], &stop()).unwrap_err().contains("no file"));
    assert!(p.set(&find(&p, "Your picture"), "x", false, &stop()).unwrap_err().contains("upload"));
}
#[test]
fn every_kind_of_field() {
    let p = open("fields.html");
    let ok = |name: &str, value: &str, after: &str| { let d = set(&p, name, value); assert!(d.seen != Some(false) && (d.change.contains(after) || d.now.told(20_000).contains(after)), "{name}: {:?} {d}\n{}", d.seen, d.now.told(9000)); d };
    ok("Name", "Åsa Öberg", "name is Åsa Öberg");
    assert_eq!(ok("Name", "", "Field \"Name\": empty").before.as_deref(), Some("Åsa Öberg"));
    ok("Story", "one\ntwo", "one two");
    ok("Amount", "250", "250");
    ok("Phone", "0701234567", "070-123 4567");
    let d = set(&p, "Short", "123456789");
    assert!(d.seen == Some(false) && d.change.contains("It holds \"12345\" now"), "{d}");
    assert!(p.set(&find(&p, "Fixed"), "x", false, &stop()).unwrap_err().contains("only be read"));
    ok("Day", "2026-12-24", "day = 2026-12-24");
    assert!(p.set(&find(&p, "Day"), "24/12", false, &stop()).unwrap_err().contains("2026-12-24"));
    ok("Hour", "14:30", "hour = 14:30");
    ok("When", "2026-12-24 14:30", "when = 2026-12-24T14:30");
    ok("Month", "2026-12", "month = 2026-12");
    ok("Volume", "35", "vol = 35");
    ok("Volume", "50%", "vol = 25");
    ok("Colour", "#1a2b3c", "col = #1a2b3c");
    ok("Land", "sweden", "land = se");
    let e = p.set(&find(&p, "Land"), "Finland", false, &stop()).unwrap_err();
    assert!(e.contains("Sweden") && e.contains("Norway") && !e.contains("Denmark"), "{e}");
    ok("Toppings", "Ham, Onion", "top = Ham,Onion");
    ok("I agree", "true", "tick = true");
    assert!(ok("I agree", "yes", "on").what.contains("already"));
    ok("I agree", "false", "tick = false");
    ok("Dark mode", "on", "sw = true");
    ok("Large", "true", "Radio \"Large\" (on");
    ok("Letter", "new words", "new words");
    ok("Letter", "first\nsecond", "first second");
    ok("Fruit", "Pear", "Pear");
    let e = p.set(&find(&p, "Fruit"), "Stone", false, &stop()).unwrap_err();
    assert!(e.contains("Fruit 1"), "{e}");
    ok("City", "Umeå", "city Umeå");
    ok("City", "Lund", "city Lund");
    ok("Heat", "24", "24");
    ok("Code list", "Beta", "Beta");
}
#[test]
fn secrets_are_never_told() {
    let p = open("secret.html");
    let look = |p: &Page| { let t = p.look(&stop()).unwrap(); let s = format!("{} {:?}", t.told(9000), t); for a in ["hunter2", "4111", "1234", "sk-abc", "dotted", "Saldo", "12 345", "Pay all"] { assert!(!s.contains(a), "{a} is in\n{}", t.told(9000)); } s };
    let s = look(&p);
    assert!(s.contains("anna") && s.contains("22222") && s.contains("secret: only the person") && s.contains("part here that is private"), "{s}");
    let d = click(&p, "Show password");
    assert!(!format!("{d:?}").contains("hunter2"));
    look(&p);
    for f in ["Password", "Card", "PIN"] { let e = p.set(&find(&p, f), "x", false, &stop()).unwrap_err(); assert!(e.contains("secret"), "{e}"); assert!(find(&p, f).value.is_none()); }
    p.click(&find(&p, "PIN"), &Click::default(), &stop()).unwrap();
    assert!(p.key("5", &stop()).unwrap_err().contains("secret") && p.type_text("5", false, &stop()).unwrap_err().contains("secret") && p.key("Tab", &stop()).is_ok());
    assert!(!p.text(9000, &stop()).unwrap().contains("Saldo"));
    assert!(p.picture(false, &stop()).unwrap_err().contains("private"));
    let a = all();
    let e = a.web.open(&a.site.at("bank.html"), &stop()).and_then(|p| p.look(&stop())).unwrap_err();
    assert!(e.contains("private"), "{e}");
}
#[test]
fn a_huge_page_is_read_in_time() {
    let p = open("huge.html");
    let t = Instant::now();
    let l = p.look(&stop()).unwrap();
    assert!(!l.whole && l.items.len() < 2000 && l.told(5000).contains("Do 3") && t.elapsed() < Duration::from_millis(1500), "{:?} {}", t.elapsed(), l.items.len());
    // Out of sight and not read, and found all the same.
    assert_eq!(find(&p, "Do 15000").name, "Do 15000");
    click(&p, "At the very end");
    assert!(see(&p).contains("Do 19999"));
}
#[test]
fn the_main_text() {
    let a = all();
    let p = open("article.html");
    let s = p.text(9000, &stop()).unwrap();
    for x in ["# The cow of Lund\n", "A cow walked through the town", "waited for a train", "## What the police say", "“It is a cow”, said a spokesman — and hung up", "- It is brown\n- It is about five years old, with white feet\n  - four of them", "> Never seen anything like it.", "Cows seen\n| Year | Cows |\n|---|---|\n| 2024 | 0 |\n| 2025 | 1 |", "```\ncow --go\n  station\n```", "mc^2", "`cow --stop`"] { assert!(s.contains(x), "{x} is not in\n{s}"); }
    for x in ["Sport", "cookies", "Ten best", "All rights", "shoes", "[1]"] { assert!(!s.contains(x), "{x} is in\n{s}"); }
    // The same without the browser.
    let r = wf_web::read(&a.site.plain("article.html"), 9000, &Default::default(), &stop()).unwrap().unwrap();
    assert_eq!(r, s);
    let r = wf_web::read(&a.site.plain("results.html"), 9000, &Default::default(), &stop()).unwrap().unwrap();
    for x in ["### All about cows (https://cows.example/a?x=1&y=2)", "Cows are large animals", "### Cow - Farm Example", "called a heifer", &format!("### A local cow (http://localhost:{}/local)", a.site.port)] { assert!(r.contains(x), "{x} is not in\n{r}"); }
    for x in ["Images", "Terms"] { assert!(!r.contains(x), "{x} is in\n{r}"); }
    assert!(p.text(200, &stop()).unwrap().chars().count() <= 200);
}
#[test]
fn a_page_is_read_without_the_browser() {
    let a = all();
    let read = |p: &str| wf_web::read(&a.site.plain(p), 5000, &Default::default(), &stop());
    assert!(read("latin").unwrap().unwrap().contains("Smörgåsbord för alla"));
    assert_eq!(read("shell"), Ok(None));
    assert!(read("status?n=404").unwrap_err().contains("404"));
    assert_eq!(read("status?n=403"), Ok(None));
    assert!(read("download?name=a.bin").unwrap_err().contains("file"));
    assert!(read("bank.html").unwrap_err().contains("private"));
    assert_eq!(read("slow?say=plain%20words").unwrap().as_deref(), Some("plain words"));
}
#[test]
fn addresses_that_lead_nowhere() {
    let a = all();
    let t = Instant::now();
    let port = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap().port() };
    let e = a.web.open(&format!("http://127.0.0.1:{port}/x"), &stop()).err().unwrap();
    assert!(e.contains("the site does not answer") && t.elapsed() < Duration::from_secs(60), "{e} {:?}", t.elapsed());
    assert!(a.web.open("file:///C:/no/such/file.html", &stop()).err().unwrap().contains("no such file"));
    let p = open("status?n=404");
    assert_eq!(p.look(&stop()).unwrap().status, Some(404));
    p.go(&a.site.at("redirect?to=/basic.html"), &stop()).unwrap();
    assert!(p.address().ends_with("/basic.html"));
    p.go(&a.site.at("basic.html#main"), &stop()).unwrap();
    // One that never answers is an error, and where one was is still there.
    let e = p.go(&a.site.at("hang"), &Stop::new()).unwrap_err();
    assert!(e.contains("did not answer in time") && p.address().contains("/basic.html") && see(&p).contains("Basket"), "{e}");
    p.back(&stop()).unwrap();
    // The one before is still whole, and is there at once. A busy computer gets three tries.
    let quickest = (0..3).map(|_| { p.go(&a.site.at("article.html"), &stop()).unwrap(); let t = Instant::now(); p.back(&stop()).unwrap(); assert!(see(&p).contains("Basket")); t.elapsed() }).min().unwrap();
    assert!(quickest < Duration::from_secs(1), "{quickest:?}");
    let new = open("basic.html");
    assert!(new.back(&stop()).unwrap_err().contains("no page before"));
}
#[test]
fn the_pointer_drags_and_hovers() {
    let p = open("dnd.html");
    let d = p.drag(&find(&p, "Card"), &find(&p, "Done column"), &stop()).unwrap();
    assert!(d.change.contains("dropped card"), "{d}");
    let d = p.drag(&find(&p, "Move me"), &find(&p, "Corner"), &stop()).unwrap();
    assert!(d.change.contains("moved to 650 350"), "{d}");
    let d = p.hover(&find(&p, "Hover me"), &stop()).unwrap();
    assert!(d.change.contains("menu is open"), "{d}");
}
#[test]
fn the_clipboard_is_left_alone() {
    let p = open("fields.html");
    set(&p, "Name", "mine");
    for k in ["ctrl+c", "ctrl+v", "ctrl+x", "shift+insert"] { assert!(p.key(k, &stop()).unwrap_err().contains("clipboard"), "{k}"); }
    p.key("ctrl+a", &stop()).unwrap();
    p.key("Backspace", &stop()).unwrap();
    assert_eq!(find(&p, "Name").value.as_deref(), Some(""));
    p.type_text("typed", false, &stop()).unwrap();
    assert_eq!(find(&p, "Name").value.as_deref(), Some("typed"));
}
#[test]
fn a_stop_is_heard_at_once() {
    let p = open("late.html");
    for what in ["find", "wait", "press"] {
        let s = Stop::new();
        let (s2, i) = (s.clone(), if what == "press" { Some(find(&p, "Fetch it")) } else { None });
        let t = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(250)); s2.set(); Instant::now() });
        let e = match what { "find" => p.find("No such", &Look { patience: Some(Duration::from_secs(9)), ..Default::default() }, &s).err(), "wait" => p.wait_for("No such", false, Duration::from_secs(9), &s).err(), _ => p.click(&i.unwrap(), &Click::default(), &s).err() };
        let late = t.join().unwrap().elapsed();
        assert!(e.as_deref().is_some_and(|e| e.contains("stopped")) && late < Duration::from_millis(60), "{what}: {e:?} {late:?}");
    }
}
#[test]
fn several_pages_at_once() {
    let t = Instant::now();
    std::thread::scope(|s| { for _ in 0..4 { s.spawn(|| { let p = open("late.html"); assert!(click(&p, "Fetch it").change.contains("Got an answer")); p.close(); }); } });
    // One after another they would take more than six seconds with their waiting alone.
    println!("four pages at once: {:?}", t.elapsed());
}
#[test]
fn pictures() {
    let p = open("basic.html");
    let (a, b) = (p.picture(false, &stop()).unwrap(), p.picture(true, &stop()).unwrap());
    assert!(a.starts_with(&[0xFF, 0xD8]) && b.starts_with(&[0xFF, 0xD8]) && b.len() > a.len() / 2);
}
#[test]
fn odd_things_do_no_harm() {
    let p = open("odd.html");
    assert_eq!(p.look(&stop()).unwrap().asks, None);
    for (b, after) in [("Print", "printed"), ("Half a letter", "half"), ("Bad title", "title"), ("Script link", "script link"), ("Many boxes", "enough"), ("Work", "worked hard")] { let d = click(&p, b); assert!(d.seen == Some(true) && d.change.contains(after), "{b}: {d}"); }
    for b in ["Where am I", "Notes"] { let t = Instant::now(); let d = click(&p, b); println!("{b}: {:?} {d} {:?}", d.seen, t.elapsed()); }
    let d = p.set(&find(&p, "Say"), "hello", true, &stop()).unwrap();
    assert!(d.now.told(900).contains("hello"), "{d}");
    // A page behind a question for a name, which only the person can answer.
    let t = Instant::now();
    let r = p.go(&all().site.at("secret-door"), &stop());
    assert!(r.as_ref().is_err_and(|e| e.contains("show()")));
    println!("a door: {r:?} {:?} {}", t.elapsed(), p.look(&stop()).map(|l| l.told(500)).unwrap_or_else(|e| e));
    assert!(t.elapsed() < Duration::from_secs(15));
    let d = p.go(&all().site.at("pdf"), &stop());
    println!("a pdf: {d:?} {}", p.look(&stop()).map(|l| l.told(500)).unwrap_or_else(|e| e));
    assert_eq!(p.downloads().len(), 1);
    let p = open("pdf");
    assert!(see(&p).contains("has been saved"), "{}", see(&p));
}
#[test]
fn a_list_of_the_browsers_own_is_not_pressed() {
    let p = open("fields.html");
    let e = p.click(&find(&p, "Land"), &Click::default(), &stop()).unwrap_err();
    assert!(e.contains("set()") && e.contains("Norway"), "{e}");
}
/// A browser of its own, for it is ended here.
#[test]
fn it_is_ended_and_comes_back_as_it_was() {
    let a = all();
    let _ = std::fs::remove_dir_all(scratch("kept-2"));
    let web = Web::new(&scratch("kept"));
    let at = a.site.at("odd.html");
    let p = web.open(&at, &stop()).unwrap();
    let first = p.look(&stop()).unwrap();
    web.rest(Duration::from_secs(60));
    assert!(web.is_running());
    web.rest(Duration::ZERO);
    assert!(!web.is_running());
    // Who one is, is still known, though the site gave the mark for as long as the browser is open only.
    let t = p.look(&stop()).unwrap();
    assert!(t.address == at && t.told(900).contains("You are who=anna"), "{} {}", first.told(900), t.told(900));
    assert!(click(&p, "Print").seen == Some(true));
    // A second worker gets one beside it.
    let other = Web::new(&scratch("kept"));
    let q = other.open(&at, &stop()).unwrap();
    assert!(see(&q).contains("You are nobody"));
    other.end();
    web.end();
}
/// This program runs itself, opens a page there and is ended from outside, as if it had crashed.
#[test]
fn it_ends_with_us_whatever_happens() {
    let profile = scratch("child");
    if std::env::var_os("WF_WEB_CHILD").is_some() {
        let web = Web::new(&profile);
        let _p = web.open(&Site::start().at("basic.html"), &stop()).unwrap();
        println!("it is open");
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    use std::io::{BufRead, BufReader};
    let mut c = std::process::Command::new(std::env::current_exe().unwrap()).args(["it_ends_with_us_whatever_happens", "--exact", "--nocapture"]).env("WF_WEB_CHILD", "1").stdout(std::process::Stdio::piped()).spawn().unwrap();
    let is_open = BufReader::new(c.stdout.take().unwrap()).lines().map_while(Result::ok).any(|l| l.contains("it is open"));
    let is_held = || std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0).open(profile.join("lockfile")).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
    let was_held = is_held();
    let _ = c.kill();
    let _ = c.wait();
    assert!(is_open && was_held, "open: {is_open}, held: {was_held}");
    // It is ended at once, but a busy computer takes its time to clear away eight programs.
    assert!(Stop::new().until(Duration::from_secs(30), || (!is_held()).then_some(())).is_some(), "the browser is still there");
    let web = Web::new(&profile);
    web.open(&all().site.at("basic.html"), &stop()).unwrap();
    web.end();
}
/// What stands there twice, for the eye and for the ear; what comes up when one gets there; frames of the old kind.
#[test]
fn what_is_seen_and_what_is_said() {
    let p = open("cards.html");
    let s = see(&p);
    for a in ["Price 135.50 kr", "240 kr", "Was dearer", "What comes up later", "Button \"Order oak\""] { assert!(s.contains(a), "{a} is not in\n{s}"); }
    for a in ["Never", "shopping_cart", "13550", "135 50"] { assert!(!s.contains(a), "{a} is in\n{s}"); }
    let t = p.text(9000, &stop()).unwrap();
    for a in ["Price 135.50 kr", "240 kr", "Was dearer", "## What comes up later", "Oak and birch"] { assert!(t.contains(a), "{a} is not in\n{t}"); }
    assert!(!t.contains("Never") && !t.contains("shopping_cart"), "{t}");
    click(&p, "Order oak");
    assert_eq!(p.look(&stop()).unwrap().title, "pressed");
    let s = see(&open("old.html"));
    assert!(s.contains("On the left") && s.contains("On the right"), "{s}");
}
