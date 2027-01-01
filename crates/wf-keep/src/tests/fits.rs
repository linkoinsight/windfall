use super::*;
use crate::{Fit, Reflexes};
use std::time::Instant;

fn of(languages: &str, all: &[(&str, &str, &str)]) -> (Folder, Reflexes) {
    let f = Folder::new();
    let (mut r, _) = Reflexes::open(&f, &languages.split(' ').map(str::to_string).collect::<Vec<_>>());
    for (words, language, source) in all { let l = r.learn(words, language, source, &may).unwrap(); r.went(&l.id, true, false).unwrap(); }
    (f, r)
}
fn gap(f: Option<Fit>) -> String { f.map_or_else(|| "-".into(), |f| f.with.iter().map(|w| w.1.as_str()).collect::<Vec<_>>().join("|")) }

#[test]
fn a_gap_holds_a_name_and_not_half_a_sentence() {
    let (_f, r) = of("en", &[("open {x}", "en", "x => open(x)"), ("send {what} to {who}", "en", "(what, who) => { type(what); click(who); }"), ("make the {x} louder", "en", "x => set(x, 80)")]);
    for (said, is) in [
        ("open Paint", "Paint"), ("Open paint.", "paint"), ("Could you please open Paint?", "Paint"), ("open Visual Studio Code", "Visual Studio Code"), ("open C++", "C++"), ("open .NET docs", ".NET docs"), ("open report_2026.docx", "report_2026.docx"), ("open C:\\temp\\", "C:\\temp\\"),
        ("open https://example.com/?a=1", "https://example.com/?a=1"), ("open C# notes", "C# notes"), ("open \"Paint and draw\"", "Paint and draw"), ("open “To do”!", "To do"), ("open O2", "O2"), ("open Smith (old)", "Smith (old)"), ("OPEN PAINT", "PAINT"), ("open  Paint ", "Paint"), ("open 7-Zip", "7-Zip"), ("open 50% grey", "50% grey"),
        ("send hello to Anna", "hello|Anna"), ("send flowers to Anna Berg", "flowers|Anna Berg"), ("make the music louder", "music"),
        // Half a sentence, two things, a description, another time.
        ("open Paint and draw a cat", "-"), ("open Paint then Word", "-"), ("open Paint, draw a cat", "-"), ("open Paint. Draw something", "-"), ("open Paint or Word", "-"), ("open Paint draw a cat", "-"), ("open the last one", "-"), ("open it", "-"), ("open my report", "-"), ("open Paint tomorrow", "-"),
        ("open Paint on Monday", "-"), ("open Paint Monday", "-"), ("open Paint Wednesday morning", "-"), ("open Paint at 8", "-"), ("open Paint 15:30 sharp", "-"), ("open Paint again", "-"), ("open Paint if you can", "-"), ("open Paint not Word", "-"), ("open Paint without saving", "-"), ("open Paint - draw", "-"), ("open Paint & Word", "-"), ("open", "-"), ("open ...", "-"), ("open {x}", "-"),
        ("don't open Paint", "-"), ("never open Paint", "-"), ("open Paint, please, and then close it", "-"), ("what does open Paint do", "-"), ("open one two three four five six seven", "-"), ("open what I had yesterday", "-"), ("open Anna's mail", "Anna's mail"), ("open don't panic", "-"), ("open it's fine", "-"), ("open Anna’s", "Anna’s"), ("open\nPaint", "-"), ("open Paint\nopen Word", "-"),
        ("send hello to Anna to Bo", "-"), ("send to Anna", "-"), ("send hello to", "-"), ("send a mail to Anna", "-"), ("send hello to Anna and Bo", "-"), ("make the louder", "-"),
        ("", "-"), ("   ", "-"), ("?!", "-"), ("'", "-"), ("open '", "-"), ("open \u{200b}", "-"), ("open \u{1F600}", "-"),
    ] { assert_eq!(gap(r.fits(said)), is, "{said}"); }
    // What is made plain already fits as well.
    assert_eq!(gap(r.fits(&wf_words::plain("Please open Visual Studio Code!", "en"))), "visual studio code");
    assert!(r.fits(&"open ".repeat(100_000)).is_none());
}

#[test]
fn in_every_language() {
    // A sentence that fits, and the same with "and …", "tomorrow" or "the last one" after it.
    let mut wrong = Vec::new();
    for (l, words, yes, noes) in [
        ("en", "open {x}", "Open Paint", ["Open Paint and draw a cat", "Open Paint tomorrow", "Open the last one"]),
        ("sv", "öppna {x}", "Öppna Paint", ["Öppna Paint och rita en katt", "Öppna Paint imorgon", "Öppna den senaste"]),
        ("no", "åpne {x}", "Åpne Paint", ["Åpne Paint og tegn en katt", "Åpne Paint senere", "Åpne den siste"]),
        ("da", "åbn {x}", "Åbn Paint", ["Åbn Paint og tegn en kat", "Åbn Paint i morgen", "Åbn den sidste"]),
        ("fi", "avaa {x}", "Avaa Paint", ["Avaa Paint ja piirrä kissa", "Avaa Paint huomenna", "Avaa se viimeinen"]),
        ("de", "öffne {x}", "Öffne Paint", ["Öffne Paint und zeichne eine Katze", "Öffne Paint morgen", "Öffne das letzte"]),
        ("nl", "open {x}", "Open Paint", ["Open Paint en teken een kat", "Open Paint morgen", "Open de laatste"]),
        ("fr", "ouvre {x}", "Ouvre Paint", ["Ouvre Paint et dessine un chat", "Ouvre Paint demain", "Ouvre l'agenda"]),
        ("es", "abre {x}", "Abre Paint", ["Abre Paint y dibuja un gato", "Abre Paint mañana", "Abre el último"]),
        ("pt", "abre {x}", "Abre Paint", ["Abre Paint e desenha um gato", "Abre Paint amanhã", "Abre o último"]),
        ("it", "apri {x}", "Apri Paint", ["Apri Paint e disegna un gatto", "Apri Paint domani", "Apri l'ultimo"]),
        ("ro", "deschide {x}", "Deschide Paint", ["Deschide Paint și desenează o pisică", "Deschide Paint mâine", "Deschide ultimul"]),
        ("pl", "otwórz {x}", "Otwórz Paint", ["Otwórz Paint i narysuj kota", "Otwórz Paint jutro", "Otwórz ten ostatni"]),
        ("cs", "otevři {x}", "Otevři Paint", ["Otevři Paint a nakresli kočku", "Otevři Paint zítra", "Otevři ten poslední"]),
        ("sk", "otvor {x}", "Otvor Paint", ["Otvor Paint a nakresli mačku", "Otvor Paint zajtra", "Otvor ten posledný"]),
        ("hu", "nyisd {x}", "Nyisd Paint", ["Nyisd Paint és rajzolj egy macskát", "Nyisd Paint holnap", "Nyisd az utolsót"]),
        ("hr", "otvori {x}", "Otvori Paint", ["Otvori Paint i nacrtaj mačku", "Otvori Paint sutra", "Otvori zadnji"]),
        ("sl", "odpri {x}", "Odpri Paint", ["Odpri Paint in nariši mačko", "Odpri Paint jutri", "Odpri zadnji"]),
        ("bg", "отвори {x}", "Отвори Paint", ["Отвори Paint и нарисувай котка", "Отвори Paint утре", "Отвори последния"]),
        ("el", "άνοιξε {x}", "Άνοιξε Paint", ["Άνοιξε Paint και ζωγράφισε μια γάτα", "Άνοιξε Paint αύριο", "Άνοιξε το τελευταίο"]),
        ("et", "ava {x}", "Ava Paint", ["Ava Paint ja joonista kass", "Ava Paint homme", "Ava viimane"]),
        ("lv", "atver {x}", "Atver Paint", ["Atver Paint un uzzīmē kaķi", "Atver Paint rīt", "Atver pēdējo"]),
        ("lt", "atidaryk {x}", "Atidaryk Paint", ["Atidaryk Paint ir nupiešk katę", "Atidaryk Paint rytoj", "Atidaryk paskutinį"]),
        ("ru", "открой {x}", "Открой Paint", ["Открой Paint и нарисуй кота", "Открой Paint завтра", "Открой последний"]),
        ("uk", "відкрий {x}", "Відкрий Paint", ["Відкрий Paint і намалюй кота", "Відкрий Paint завтра", "Відкрий останній"]),
        ("mt", "iftaħ {x}", "Iftaħ Paint", ["Iftaħ Paint u pinġi qattus", "Iftaħ Paint għada", "Iftaħ l-aħħar"]),
    ] {
        let (_f, r) = of(l, &[(words, l, "x => open(x)")]);
        if gap(r.fits(yes)) != "Paint" { wrong.push(format!("{l}: {yes} gives {}", gap(r.fits(yes)))); }
        for no in noes { if r.fits(no).is_some() { wrong.push(format!("{l}: {no} gives {}", gap(r.fits(no)))); } }
        // The day of the week in that language, as Windows has it.
        let day = wf_base::place::date(&wf_base::time::utc(0.0).unwrap(), Some(l), Some("dddd"));
        let said = format!("{yes} {day}");
        if r.fits(&said).is_some() { wrong.push(format!("{l}: {said} gives {}", gap(r.fits(&said)))); }
        // No small word is a word that says what to do.
        for w in crate::words::small(l).runs.iter().filter(|w| *w != "do") { if crate::small::SMALL.iter().find(|s| s.0 == l).unwrap().1.split(' ').any(|s| crate::words::squeezed(s) == *w) { wrong.push(format!("{l}: {w} is both")); } }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(crate::small::SMALL.iter().map(|s| s.0).collect::<Vec<_>>(), wf_words::languages().iter().map(|l| l.0).collect::<Vec<_>>());
}

#[test]
fn two_that_fit_alike_fit_nothing() {
    let (_f, mut r) = of("en", &[("open {x}", "en", "x => open(x)"), ("{x} notes", "en", "x => open(x + \" notes\")"), ("play the news", "en", "() => open(\"News\")")]);
    assert_eq!(gap(r.fits("open Paint")), "Paint");
    assert_eq!(gap(r.fits("open notes")), "-");
    assert_eq!(gap(r.fits("shopping notes")), "shopping");
    // The very words of something they saved go before a gap.
    r.save("open work", "en", "open(\"Teams\"); open(\"Outlook\");").unwrap();
    let f = r.fits("Open work!").unwrap();
    assert!(f.with.is_empty() && f.reflex.is_saved);
    // Without the space, with another accent, and after "run".
    r.save("Café report", "en", "open(\"Report\")").unwrap();
    for said in ["cafe report", "caféreport", "run café report", "Start cafe report.", "open the café report"] { assert_eq!(r.fits(said).map(|f| f.reflex.id), (!said.contains("the")).then(|| "café-report".to_string()), "{said}"); }
    // What is learned is not said without its spaces.
    assert!(r.fits("playthenews").is_none() && r.fits("play the news").is_some());
}

#[test]
fn quick_with_five_hundred() {
    let f = Folder::new();
    let folder = f.join("macros");
    std::fs::create_dir_all(&folder).unwrap();
    for i in 0..500 {
        let (words, gaps) = match i % 5 { 0 => (format!("open {{x}} number{i}"), arr(&["x"])), 1 => (format!("send {{a}} towards {{b}} number{i}"), arr(&["a", "b"])), 2 => (format!("{{x}} number{i}"), arr(&["x"])), _ => (format!("morning report number {i}"), arr(&[])) };
        let j = wf_base::obj! { "voiceTriggers": arr(&[&words]), "script": format!("open(\"{i}\")"), "gaps": gaps, "language": ["en", "sv", "de"][i % 3], "saved": i % 2 == 0 };
        std::fs::write(folder.join(format!("r{i}.json")), j.pretty()).unwrap();
    }
    let t = Instant::now();
    let (r, troubles) = Reflexes::open(&f, &svs(&["sv", "en", "de"]));
    let opened = t.elapsed();
    assert!(troubles.is_empty() && r.all().len() == 500);
    for _ in 0..3 { r.fits("open something number0"); }
    let said = ["open Visual Studio Code number0", "morning report number 3", "send a long letter about something towards Anna number1", "write a letter to my landlord about the heating and say that it has been cold for a week now", "open Paint"];
    let mut worst = 0.0f64;
    for s in said { let mut all: Vec<f64> = (0..200).map(|_| { let t = Instant::now(); std::hint::black_box(r.fits(s)); t.elapsed().as_secs_f64() * 1e6 }).collect(); all.sort_by(f64::total_cmp); println!("{:6.0} us in the middle, {:6.0} us at 95 of 100: {s}", all[100], all[190]); worst = worst.max(all[100]); }
    println!("500 read in {opened:?}");
    assert!(worst < 1000.0, "{worst} us");
    assert_eq!(gap(r.fits(said[0])), "Visual Studio Code");
}
fn arr(all: &[&str]) -> Json { Json::List(all.iter().map(|s| (*s).into()).collect()) }
