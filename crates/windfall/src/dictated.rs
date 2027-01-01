//! What was dictated, the way somebody would have written it: without "um", without the word that was begun twice, and without what they took back
//! with "scratch that". It is done here, at once and without any AI, so it only touches what cannot be meant.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wf_lang::regex::{Found, Regex};

/// What people do when they speak, in one language.
struct Habits {
    language: &'static str,
    /// Sounds that are no words in that language. "Um" is one in English, and "one" in Portuguese.
    sounds: &'static str,
    /// Words that are never right twice in a row. "That that" and "nous nous" are, and so is what belongs to the word before it: "slå på på måndag", "jag tycker att att träna är bäst". "Men men" is a saying.
    twice: &'static str,
    /// Those of them that are not right with a comma between them either. "Det är jag, jag kommer" is.
    also_with_comma: &'static str,
    /// It takes back the sentence before, or as much of it as is said anew: "on Saturday, scratch that, on Sunday".
    takes_back: &'static str,
}
const fn of(language: &'static str, sounds: &'static str, twice: &'static str, also_with_comma: &'static str, takes_back: &'static str) -> Habits { Habits { language, sounds, twice, also_with_comma, takes_back } }
const ALL: [Habits; 12] = [
    of("en", "um uh er", "the an i and but i'm it's to of we if they", "the an i and but i'm it's", "scratch that|strike that"),
    of("sv", "öh äh eh hm", "och jag vi en", "och", "stryk det där|stryk det"),
    of("no", "øh æh eh hm", "og å jeg vi en", "og å", "stryk det"),
    of("da", "øh æh eh hm", "og jeg vi en", "og", "slet det|stryg det"),
    of("de", "äh öh hm", "und ich ein eine wir", "und", "streich das|streiche das"),
    of("nl", "eh uh hm", "en ik een we wij", "en", "schrap dat"),
    of("fr", "heu hum", "je et mais le les un une avec", "je et mais", "efface ça|raye ça"),
    of("es", "ehh mmm", "y el pero yo un una con", "y el pero", "borra eso|tacha eso"),
    of("it", "ehh mmm", "e il ma io un una con", "e il", "cancella questo|cancella quello"),
    of("pt", "hum hã", "e mas eu um uma com", "e mas", "apaga isso|risca isso"),
    of("fi", "öö ööh öh", "ja että mutta minä me", "ja että mutta", "pyyhi se"),
    of("pl", "yyy eee hm", "i że ja my", "i że", "skreśl to"),
];
/// Sounds that are no word anywhere.
const EVERYWHERE: &str = "uhm umm uhh ehm erm ähm öhm øhm euh hmm";
/// "Um acht", "Er hat Zeit", "Det er bra", "Er is koffie", "Jag ser er".
const WORDS_ELSEWHERE: [(&str, &str); 2] = [("um", "de pt"), ("er", "de nl sv no da")];

/// Stands where a sentence has lost its first word, until the next one has got its capital letter.
const BEGINS: char = '\u{1}';
const ENDS: [char; 4] = ['.', '!', '?', '…'];

/// `language` is the one it was said in, and `theirs` are those they speak. Empty when nothing is left of it.
pub fn tidy(spoken: &str, language: &str, theirs: &[String]) -> String {
    let text = spoken.trim();
    if text.is_empty() { return String::new(); }
    let sounds = habits(language).map_or("", |h| h.sounds);
    let (tidy, is_taken_back) = tidied(text, language, sounds);
    // English is also what it is taken for when nobody can tell. Whoever has one of those languages as well has to have said something that is English and nothing else.
    if language != "en" { return tidy; }
    let known: Vec<&str> = theirs.iter().filter_map(|l| wf_words::known(l)).collect();
    let is_theirs = |(_, of): &(&str, &str)| of.split(' ').any(|l| known.contains(&l));
    // Somebody who says "scratch that" speaks English, also when nothing is left of it.
    if !WORDS_ELSEWHERE.iter().any(is_theirs) || is_taken_back || !tidy.is_empty() && known.iter().all(|l| wf_words::language_of(&tidy, &[l.to_string()]) == Some("en")) { return tidy; }
    let fewer: Vec<&str> = sounds.split(' ').filter(|s| !WORDS_ELSEWHERE.iter().any(|w| w.0 == *s && is_theirs(w))).collect();
    tidied(text, language, &fewer.join(" ")).0
}

fn habits(language: &str) -> Option<&'static Habits> { ALL.iter().find(|h| h.language == language) }

struct Patterns { sound: Regex, twice: Option<Regex>, back: Option<Regex>, sentence: Regex, before_a_mark: Regex, spaces: Regex }
/// Made once for each language, and nothing is changed when one of them cannot be.
fn patterns(language: &str, sounds: &str) -> Option<Rc<Patterns>> {
    thread_local! { static MADE: RefCell<HashMap<(String, String), Option<Rc<Patterns>>>> = RefCell::new(HashMap::new()); }
    MADE.with(|m| m.borrow_mut().entry((language.into(), sounds.into())).or_insert_with(|| make(language, sounds).map_err(|e| wf_base::log::note("dictate", &e)).ok().map(Rc::new)).clone())
}
/// Large or small, letter by letter: what has to be small in one place and may be either in another cannot be told by a flag for all of it.
fn either(word: &str) -> String { word.chars().map(|c| match c { '\'' | '’' => "['’]".to_string(), c if c.is_alphabetic() => format!("[{c}{}]", c.to_uppercase()), c => c.to_string() }).collect() }
fn make(language: &str, sounds: &str) -> Result<Patterns, String> {
    let any = |words: &str| words.split([' ', '|']).filter(|w| !w.is_empty()).map(either).collect::<Vec<_>>().join("|");
    let all = any(&format!("{EVERYWHERE} {sounds}"));
    let (word, ends) = (r"\p{L}\p{N}'’\-", ".!?…");
    let h = habits(language);
    let back = |h: &Habits| {
        let whole = h.takes_back.split('|').map(either).collect::<Vec<_>>().join("|");
        let large = h.takes_back.split('|').map(|b| { let mut c = b.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }).collect::<Vec<String>>().join("|");
        let breath = if h.language == "en" { format!(r"|((?<=[\p{{L}}\p{{N}}]\s+){}(?:,(?=\s)|(?=\s)))", either("scratch that")) } else { String::new() };
        // A sentence of its own is also one that has the capital letter and not the full stop before it.
        Regex::new(&format!(r"(?:(?<=^|[.,!?;…{BEGINS}]\s*)(?:{whole})|(?<=\s)(?:{large}))(?:((?:\s*[.,!?;…])+|\s*$)|(?=\s)){breath}"), "u")
    };
    Ok(Patterns {
        // One in capitals is a name, such as ER.
        sound: Regex::new(&format!(r",?\s*(?<![{word}])(?!\p{{Lu}}{{2}})({all})(?:[,\s]+(?:{all}))*(?![{word}])(?:,|([{ends}]+))?"), "u")?,
        twice: h.map(|h| Regex::new(&format!(r"(?<![{word}])(?:({})(?:,?\s+\1)+|({})(?:\s+\2)+)(?![{word}])", any(h.also_with_comma), any(h.twice)), "iu")).transpose()?,
        back: h.map(back).transpose()?,
        sentence: Regex::new(&format!(r"{BEGINS}[\s,;]*(\p{{L}}?)"), "u")?,
        before_a_mark: Regex::new(&format!(r"[\s,]+([{ends}])|\s+([,;:])"), "u")?,
        spaces: Regex::new(r"\s{2,}", "u")?,
    })
}

fn find(r: &Regex, text: &str, from: usize) -> Option<Found> { r.find(text, from).ok().flatten() }
fn group<'a>(text: &'a str, m: &Found, n: usize) -> Option<&'a str> { m.get(n).copied().flatten().and_then(|(a, b)| text.get(a..b)) }
/// Every place where it fits, with what comes instead.
fn replaced(r: &Regex, text: &str, with: impl Fn(&Found) -> String) -> String {
    let (mut out, mut at, mut from) = (String::with_capacity(text.len()), 0, 0);
    while let Some(m) = find(r, text, from) {
        let Some((a, b)) = m.first().copied().flatten() else { break };
        out.push_str(&text[at..a]);
        out.push_str(&with(&m));
        at = b;
        from = if b > a { b } else { match text[b..].chars().next() { Some(c) => b + c.len_utf8(), None => break } };
    }
    out.push_str(&text[at..]);
    out
}
fn first(text: &str) -> Option<char> { text.chars().next() }

fn tidied(text: &str, language: &str, sounds: &str) -> (String, bool) {
    let Some(p) = patterns(language, sounds) else { return (text.into(), false) };
    let tidy = replaced(&p.sound, text, |m| {
        let (gone, sound, end) = (group(text, m, 0).unwrap_or_default(), group(text, m, 1).unwrap_or_default(), group(text, m, 2).unwrap_or_default());
        let before = text[..m[0].map_or(0, |w| w.0)].trim_end();
        if before.is_empty() || before.ends_with(ENDS) { return format!(" {}", if first(sound).is_some_and(char::is_uppercase) { BEGINS } else { ' ' }); }
        // Of the commas around it one stays, for it may be a list: "apples, um, pears".
        format!("{}{end}", if gone.contains(',') { ", " } else { " " })
    });
    let all = match &p.twice { Some(r) => replaced(r, &tidy, |m| group(&tidy, m, 1).or_else(|| group(&tidy, m, 2)).unwrap_or_default().into()), None => tidy };
    let tidy = match &p.back { Some(r) => without_what_was_taken_back(all.clone(), r, language == "en"), None => all.clone() };
    let is_taken_back = tidy != all;
    if tidy == text { return (tidy, false); }
    // What the sentence begins with now has the capital letter of what is gone.
    let tidy = replaced(&p.sentence, &tidy, |m| group(&tidy, m, 1).unwrap_or_default().to_uppercase());
    let tidy = replaced(&p.before_a_mark, &tidy, |m| group(&tidy, m, 1).or_else(|| group(&tidy, m, 2)).unwrap_or_default().into());
    let tidy = replaced(&p.spaces, &tidy, |_| " ".into());
    let tidy = tidy.trim().trim_start_matches([',', ';']).trim_start();
    // Nothing but a full stop is nothing.
    (if tidy.chars().any(char::is_alphanumeric) { tidy.into() } else { String::new() }, is_taken_back)
}

/// The words in it, and where each begins.
fn words(text: &str) -> Vec<(usize, &str)> {
    let is = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-');
    let (mut all, mut from) = (Vec::new(), None);
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) { match (is(c), from) { (true, None) => from = Some(i), (false, Some(f)) => { all.push((f, &text[f..i])); from = None; } _ => {} } }
    all
}
fn first_word(text: &str) -> &str { words(text).first().filter(|w| w.0 == 0).map_or("", |w| w.1) }
fn same(a: &str, b: &str) -> bool { a.replace('’', "'").to_lowercase() == b.replace('’', "'").to_lowercase() }

/// What a day, a time, a place or somebody is said anew with, and how a time is said.
const SAID_ANEW: &str = "on at in to for from by with until before after";
const TIMES: &str = "one two three four five six seven eight nine ten eleven twelve fifteen twenty thirty forty fifty half quarter past o'clock o’clock am pm noon midnight today tomorrow";
/// "I" and "I'll" are nobody's name, and what comes after a comma is no part of it.
fn is_name_or_time(said: &str) -> bool {
    let mut c = said.chars();
    let (Some(a), b) = (c.next(), c.next()) else { return false };
    !said.ends_with(',') && (a.is_ascii_digit() || a.is_uppercase() && b.is_some_and(|b| !(a == 'I' && matches!(b, '\'' | '’'))) || TIMES.split(' ').any(|t| t == said))
}
/// Whether "scratch that" takes something back though nothing parts it from what comes before. Somebody may as well be talking of a cat, and what is
/// taken out of their text by mistake is worse than what is left in, so it is only this: a name, a day or a time that is said anew, "on Saturday scratch
/// that on Sunday". `gone` was said after the word that is said again, and `rest` comes after "scratch that", from that word on.
fn is_said_anew(word: &str, gone: &str, rest: &str) -> bool {
    let said: Vec<&str> = gone.split(' ').filter(|s| !s.is_empty()).collect();
    SAID_ANEW.split(' ').any(|s| s == word) && (1..=4).contains(&said.len()) && said.iter().all(|s| is_name_or_time(s)) && is_name_or_time(first_word(rest[word.len()..].trim_start()))
}
/// Whether the sentence before is said again from its beginning, when nothing after "scratch that" says that it was meant: "I'll bring the cake on
/// Saturday. Scratch that I'll bring the cake on Sunday". Where "scratch that" begins a sentence, three words that are the same are enough. Anywhere else
/// it is a name, a day or a time that has to be said anew: "I saw Tom scratch that, I saw him do it".
fn is_begun_anew(sentence: &str, rest: &str, is_a_sentence: bool) -> bool {
    let (said, anew) = (words(sentence), words(rest));
    let n = said.iter().zip(&anew).take_while(|(a, b)| same(a.1, b.1)).count();
    if n < 2 || n == said.len() || n == anew.len() || anew[0].0 > 0 { return false; }
    is_a_sentence && n >= 3 || is_said_anew(anew[n - 1].1, &sentence[said[n].0..], &rest[anew[n - 1].0..])
}

/// `comma_ends`: "scratch that," is meant. In most languages a comma is also what parts "streich das" from "was nicht passt", and says nothing.
fn without_what_was_taken_back(mut text: String, r: &Regex, comma_ends: bool) -> String {
    // One at a time, the first one first: what is taken back can itself have come instead of something.
    let mut from = 0;
    while let Some(m) = find(r, &text, from) {
        let Some((at, to)) = m.first().copied().flatten() else { break };
        let end = group(&text, &m, 1);
        let has_end = end.is_some_and(|e| comma_ends || !e.contains(',') || e.contains(ENDS));
        // "The General Strike that the unions called": a capital letter in the middle of a sentence is a name, as long as nothing else says that it was meant.
        let in_a_sentence = text[..at].ends_with(char::is_whitespace) && text[..at].trim_end().ends_with(|c: char| c.is_alphanumeric());
        let in_one_breath = group(&text, &m, 2).is_some() || end.is_none() && in_a_sentence;
        let before = text[..at].trim_end_matches([' ', '\n', '\r', '\t', '\u{a0}', '.', '!', '?', '…', ',', ';', ':', BEGINS]);
        let begins = before.char_indices().rev().find(|(_, c)| ENDS.contains(c)).map_or(0, |(i, c)| i + c.len_utf8());
        let (head, sentence, rest) = (&before[..begins], &before[begins..], text[to..].trim_start());
        // What goes on with a word of the sentence before comes instead of that word and what followed it. What begins anew comes instead of all of it.
        let word = first_word(rest);
        let is_a_sentence = first(&text[at..]).is_some_and(char::is_uppercase) || text[..at].trim_end().ends_with(ENDS);
        let next = if !has_end && is_begun_anew(sentence, rest, is_a_sentence) { format!("{head} {BEGINS}{rest}") } else {
            // Where nothing parts the two, a longer word is more likely what is to be scratched: "strike that clause".
            let may = first(word).is_some_and(char::is_lowercase) && (end.is_some() || in_one_breath || word.chars().count() <= 3);
            let again = if may { words(sentence).into_iter().rev().find(|w| same(w.1, word)) } else { None };
            // Nothing after it says that it was meant: "scratch that itch".
            let is_meant = if in_one_breath { again.is_some_and(|(i, w)| is_said_anew(word, &sentence[i + w.len()..], rest)) } else { again.is_some() || has_end };
            if !is_meant { from = to; continue; }
            let kept = again.map_or("", |a| &sentence[..a.0]);
            if kept.trim().is_empty() { format!("{head} {BEGINS}{rest}") } else { format!("{head}{kept}{rest}") }
        };
        text = next;
        from = 0;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(l: &[&str]) -> Vec<String> { l.iter().map(|s| s.to_string()).collect() }

    /// Each line: the language, what was said, and what is written.
    #[test]
    fn what_nobody_would_have_written_is_left_out() {
        let mut wrong = Vec::new();
        for line in include_str!("dictated_out.txt").lines().filter(|l| !l.is_empty()) {
            let [language, said, written] = line.split(" | ").collect::<Vec<_>>()[..] else { panic!("{line}") };
            let got = tidy(said, language, &all(&[language]));
            if got != written.trim() { wrong.push(format!("{said}\n  gave   {got}\n  wanted {written}")); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
    #[test]
    fn what_can_be_meant_is_left_as_it_was() {
        let mut wrong = Vec::new();
        for line in include_str!("dictated_kept.txt").lines().filter(|l| !l.is_empty()) {
            let (language, said) = line.split_once(" | ").unwrap();
            let got = tidy(said, language, &all(&["en", "de", "pt", "da"]));
            if got != said { wrong.push(format!("{said}\n  gave {got}")); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
    #[test]
    fn a_sound_that_is_a_word_in_another_language_of_theirs_is_left_out_only_of_what_is_surely_english() {
        for (said, theirs, written) in [
            ("We need apples um, pears.", ["sv", "en"], "We need apples, pears."), ("Jag ser er.", ["sv", "en"], "Jag ser er."),
            ("Blue. Scratch that. Green.", ["pt", "en"], "Green."), ("Blue. Um, scratch that. Green.", ["pt", "en"], "Green."), ("Blue. Um scratch that. Green.", ["de", "en"], "Green."),
            ("Meet at five. Er, scratch that. Meet at six.", ["sv", "en"], "Meet at six."), ("Meet at five. Scratch that, um.", ["de", "en"], ""),
            ("Uh, I'm I'm ready.", ["de", "en"], "I'm ready."), ("Er is koffie.", ["nl", "en"], "Er is koffie."), ("Er.", ["de", "en"], "Er."),
            ("Um acht.", ["de-DE", "en-US"], "Um acht."), ("Jeg ser er.", ["nb-NO", "en-GB"], "Jeg ser er."),
        ] { assert_eq!(tidy(said, "en", &all(&theirs)), written, "{said}"); }
        assert_eq!(tidy("I think that, um we should er go.", "en", &all(&["en", "de"])).replace(", we", " we"), "I think that we should go.");
    }
    #[test]
    fn after_an_abbreviation_nothing_gets_a_capital_letter() { assert_eq!(tidy("Come um at 5 p.m. or later.", "en", &all(&["en"])), "Come at 5 p.m. or later."); }
    /// Whatever is said, it ends, and quickly.
    #[test]
    fn a_long_one_takes_no_time() {
        let long = "I'll bring the cake on Saturday, scratch that, on Sunday, and um the the plates. Then we go. ".repeat(60);
        let from = std::time::Instant::now();
        let got = tidy(&long, "en", &all(&["en", "de"]));
        assert!(!got.contains("scratch") && !got.contains("Saturday") && !got.contains("um "), "{got}");
        assert!(from.elapsed().as_millis() < 1500, "{:?}", from.elapsed());
    }
}
