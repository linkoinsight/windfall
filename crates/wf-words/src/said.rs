//! The few things Windfall has to understand by itself. A sentence is cut into the phrases of `said/said.json`, in one language at a time
//! ("tak" is yes in Polish and thanks in Danish), and nothing may be left over: "stop the music" is a request, "okay, stop please" is a stop.
use crate::letters::{folded, words};
use crate::pack::{KINDS, LANGUAGES};
use crate::{index, spelled};
use std::sync::OnceLock;

/// What somebody said, when it is one of the few things Windfall has to understand by itself, whole sentence only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meant {
    Stop, Yes, /** Also "no thanks" and "no, that's fine". */ No,
    /** "thanks", "okay, thank you, that's fine": the end of a talk, and an answer when something has been asked. */ Thanks,
    /** "that's all", "nothing else, thanks" */ Done,
    /** "goodbye", "stop listening" */ Bye,
    /** "take that back", "undo what you did": the last thing, and it stops what goes on */ Undo,
    /** "undo the last job": a big job that Windfall did beside, whatever was done since */ UndoJob,
    /** "that was wrong", "no, not that one" */ Wrong,
}
/// What was said to a question. `yes` is None when it was only half an answer ("please", "47"): the question stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer { pub yes: Option<bool>, pub number: Option<u32> }

const STOP: u16 = 1; const YES: u16 = 2; const NO: u16 = 4; const THANKS: u16 = 8; const FINE: u16 = 16; const ENOUGH: u16 = 32;
const DONE: u16 = 64; const BYE: u16 = 128; const UNDO: u16 = 256; const LAST: u16 = 512; const WRONG: u16 = 1024; const NOT: u16 = 2048;
/// As [`KINDS`] stands. Polite words and fillers say nothing. A bare "don't" is a no, but beside anything else it turns that round.
const SAYS: [u16; KINDS.len()] = [STOP, YES, NO, THANKS, FINE, ENOUGH, DONE, BYE, UNDO, LAST, WRONG, 0, 0, NO | NOT];
const POLITE: usize = 11;
const FILLER: usize = 12;

/// Said everywhere: as a yes, or as nothing much.
const OK: [&str; 7] = ["ok", "okay", "okej", "okey", "okei", "oke", "k"];
const HM: [&str; 30] = ["hm", "hmm", "hmmm", "mm", "mhm", "uh", "uhm", "um", "eh", "ehm", "er", "ah", "ahm", "oh", "ooh", "o", "oj", "oi", "oy", "ops", "oops", "ups", "ach", "och", "aj", "ой", "ох", "ах", "эм", "ω"];
const OURS: [&str; 1] = ["windfall"];
/// A longer sentence is about something.
const MOST: usize = 12;

type Phrases = Vec<(Vec<String>, u16)>;
fn phrases(language: usize) -> &'static Phrases {
    static ALL: [OnceLock<Phrases>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
    static NONE: Phrases = Vec::new();
    ALL.get(language).map_or(&NONE, |l| l.get_or_init(|| {
        let mut all: Phrases = Vec::new();
        for (kind, says) in SAYS.iter().enumerate() { all.extend(crate::words::said(language, kind).map(|p| (folded(p), *says))); }
        all.extend(OK.iter().flat_map(|w| [YES, FINE].map(|s| (vec![w.to_string()], s))));
        all.extend(HM.iter().chain(&OURS).map(|w| (folded(w), 0)));
        all.retain(|(p, _)| !p.is_empty());
        all
    }))
}

/// Everything the words can say in that language, one set of signs for each way to cut them. Empty when something is left over.
fn read(said: &[String], language: usize) -> Vec<u16> {
    let mut upto: Vec<Vec<u16>> = vec![Vec::new(); said.len() + 1];
    upto[0].push(0);
    for at in 0..said.len() {
        if upto[at].is_empty() { continue; }
        let (before, after) = upto.split_at_mut(at + 1);
        let (before, left) = (&before[at], &said[at..]);
        for (phrase, says) in phrases(language) {
            if !left.starts_with(phrase) { continue; }
            let Some(to) = after.get_mut(phrase.len() - 1) else { continue };
            for b in before {
                let both = b | says;
                if (both & NOT == 0 || both & !(NOT | NO) == 0) && !to.contains(&both) { to.push(both); }
            }
        }
    }
    upto.pop().unwrap_or_default()
}

/// The first of these that one of the ways to read it gives. Undoing comes before a stop, for it stops too ("wait, undo that").
fn one(ways: &[u16]) -> Option<Meant> {
    let any = |of: u16, not: u16| ways.iter().any(|w| w & of != 0 && w & not == 0);
    // "Ennyi elég" is "that will do", though "elég" alone is a stop, and "nem, így jó" is "no, that's fine" and not "not like that".
    let had_enough = any(ENOUGH | DONE, STOP | UNDO | LAST);
    let declined = ways.iter().any(|w| w & NO != 0 && w & (ENOUGH | DONE) != 0 && w & WRONG == 0);
    let found = [(LAST, 0, Meant::UndoJob), (UNDO, 0, Meant::Undo), (if had_enough { 0 } else { STOP }, 0, Meant::Stop), (if declined { 0 } else { WRONG }, 0, Meant::Wrong),
        (BYE, 0, Meant::Bye), (DONE, 0, Meant::Done), (NO, 0, Meant::No), (THANKS, YES, Meant::Thanks), (YES, 0, Meant::Yes)];
    found.into_iter().find(|(of, not, _)| any(*of, *not)).map(|f| f.2)
}

/// The person's languages and English, each once.
fn theirs(languages: &[String]) -> Vec<usize> {
    let mut all: Vec<usize> = languages.iter().filter_map(|l| index(l)).chain([0]).collect();
    let mut seen = [false; LANGUAGES.len()];
    all.retain(|l| seen.get_mut(*l).is_some_and(|s| !std::mem::replace(s, true)));
    all
}
/// The one thing all of them say, or None. Where two languages do not agree nobody can tell which was meant.
fn agreed<T: PartialEq + Copy>(all: impl Iterator<Item = T>) -> Option<T> {
    let mut found = None;
    for a in all { if *found.get_or_insert(a) != a { return None; } }
    found
}

fn meant_by(said: &[String], theirs: &[usize]) -> Option<Meant> {
    if said.is_empty() || said.len() > MOST { return None; }
    let all: Vec<Meant> = theirs.iter().filter_map(|l| one(&read(said, *l))).collect();
    if all.contains(&Meant::Stop) { return Some(Meant::Stop); }
    agreed(all.into_iter())
}

/// Every place where a number can stand in it, the longest first, with what is left without it.
fn without_number(said: &[String]) -> impl Iterator<Item = (Vec<String>, Vec<String>)> + '_ {
    let n = said.len();
    (1..=n.min(6)).rev().flat_map(move |len| (0..=n - len).map(move |at| {
        let (a, rest) = said.split_at(at);
        let (number, b) = rest.split_at(len);
        (number.to_vec(), a.iter().chain(b).cloned().collect())
    }))
}

/// In any of these languages, and English. Polite words round it do not count. The number is one that was said with a yes or a no: "yes, 47",
/// also in words. When a question stands on the screen, ask [`answer`] first.
pub fn meant(said: &str, languages: &[String]) -> Option<(Meant, Option<u32>)> {
    let (text, said, theirs) = (said, folded(said), theirs(languages));
    if said.len() > MOST { return None; }
    if let Some(m) = meant_by(&said, &theirs) { return Some((m, None)); }
    // "Don't! Stop!" is not "don't stop".
    let pieces: Vec<Option<Meant>> = text.split(['.', '!', '?', ',', ';']).map(folded).filter(|p| !p.is_empty()).map(|p| meant_by(&p, &theirs)).collect();
    if pieces.contains(&Some(Meant::Stop)) && !pieces.contains(&None) { return Some((Meant::Stop, None)); }
    without_number(&said).filter(|(_, rest)| !rest.is_empty()).find_map(|(number, rest)| {
        let m = meant_by(&rest, &theirs).filter(|m| matches!(m, Meant::Yes | Meant::No))?;
        Some((m, Some(spelled::number(&number, &theirs)?)))
    })
}

/// What was said to a question that stands on the screen, with the words on its two buttons. None when it is about something else: then it is
/// what [`meant`] says of it, or a new request. "Okay" and "okay, thanks" are a yes here.
pub fn answer(said: &str, yes: &str, no: &str, languages: &[String]) -> Option<Answer> {
    let (said, yes, no, theirs) = (folded(said), folded(yes), folded(no), theirs(languages));
    if said.is_empty() || said.len() > MOST { return None; }
    let read = |said: &[String]| answer_by(said, &yes, &no, &theirs);
    if let Some(a) = read(&said) { return Some(Answer { yes: a, number: None }); }
    without_number(&said).find_map(|(number, rest)| {
        let a = if rest.is_empty() { None } else { read(&rest)? };
        Some(Answer { yes: a, number: Some(spelled::number(&number, &theirs)?) })
    })
}
fn answer_by(said: &[String], yes: &[String], no: &[String], theirs: &[usize]) -> Option<Option<bool>> {
    // "Delete it", also with a yes or a please: what is left without the words of the button has to be an answer or nothing. The longer of the
    // two goes first: "don't save" has "save" in it.
    let mut buttons = [(yes, true), (no, false)];
    if no.len() > yes.len() { buttons.reverse(); }
    for (button, is) in buttons.into_iter().filter(|b| !b.0.is_empty()) {
        for at in 0..said.len() {
            let Some(rest) = said.get(at..).filter(|s| s.starts_with(button) || is && at == 0 && s.len() == button.len() && sounds_like(s, button)) else { continue };
            let rest: Vec<String> = said.iter().take(at).chain(rest.iter().skip(button.len())).cloned().collect();
            if rest.is_empty() { return Some(Some(is)); }
            // "Don't keep it" is neither.
            if !is && theirs.iter().any(|l| read(&rest, *l).iter().any(|w| w & NOT != 0)) { continue; }
            if let Some(a) = answer_by(&rest, &[], &[], theirs) { return Some(Some(is && a.unwrap_or(true))); }
        }
    }
    let all: Vec<Option<bool>> = theirs.iter().filter_map(|l| {
        let ways: Vec<u16> = read(said, *l).into_iter().filter(|w| w & (STOP | BYE | UNDO | LAST | WRONG) == 0 && (w & DONE == 0 || w & NO != 0)).collect();
        if ways.is_empty() { return None; }
        Some(if ways.iter().any(|w| w & NO != 0) { Some(false) } else { ways.iter().any(|w| w & YES != 0).then_some(true) })
    }).collect();
    if all.is_empty() { return None; }
    Some(agreed(all.into_iter().flatten()))
}
/// "Send" was heard as "sand". One vowel can be another when there is enough else to know the word by.
fn sounds_like(said: &[String], button: &[String]) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (said.join(" ").chars().collect(), button.join(" ").chars().collect());
    let vowel = |c: &char| "aeiouy".contains(*c);
    let wrong: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).collect();
    a.len() == b.len() && b.iter().filter(|c| c.is_alphabetic() && !vowel(c)).count() >= 3 && matches!(wrong[..], [(x, y)] if vowel(x) && vowel(y))
}

/// As it is compared: small letters, without signs, polite words and names for Windfall itself. Accents stay ("måla" is not "mala"), and so
/// does a gap, `{x}`, so that the words of a reflex can be made plain in the same way as what is said.
pub fn plain(said: &str, language: &str) -> String {
    let mut all = words(said);
    let language = index(language).unwrap_or_default();
    static LISTS: [OnceLock<[Vec<Vec<String>>; 2]>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];
    let Some(lists) = LISTS.get(language) else { return all.join(" ") };
    // Polite words stand before it, and fillers, thanks and our name at either end.
    let [before, around] = lists.get_or_init(|| {
        let list = |kinds: &[usize]| -> Vec<Vec<String>> { kinds.iter().flat_map(|k| crate::words::said(language, *k)).map(words).collect() };
        let mut around = list(&[3, FILLER]);
        around.extend(OK.iter().chain(&HM).chain(&OURS).map(|w| vec![w.to_string()]));
        let mut before = list(&[POLITE]);
        before.extend(around.iter().cloned());
        [before, around].map(|mut l| { l.retain(|p| !p.is_empty()); l })
    });
    // The longest there is, and never all of it: "thanks" is still "thanks".
    let longest = |list: &[Vec<String>], all: &[String], is: fn(&[String], &[String]) -> bool| list.iter().filter(|p| p.len() < all.len() && is(all, p)).map(Vec::len).max();
    loop {
        if let Some(n) = longest(before, &all, |all, p| all.starts_with(p)) { all.drain(..n); }
        else if let Some(n) = longest(around, &all, |all, p| all.ends_with(p)) { all.truncate(all.len() - n); }
        else { return all.join(" "); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Meant::*;
    fn all() -> Vec<String> { LANGUAGES.iter().map(|l| l.0.to_string()).collect() }
    fn of(languages: &str) -> Vec<String> { languages.split(' ').map(str::to_string).collect() }
    fn list(language: usize, kind: &str) -> Vec<&'static str> { crate::words::said(language, KINDS.iter().position(|k| *k == kind).unwrap()).collect() }

    #[test]
    fn it_is_understood_the_way_it_is_said() {
        let mut wrong = Vec::new();
        for (languages, said, is) in [
            ("sv", "Tack det var bra så.", Some(Done)), ("sv", "Tack.", Some(Thanks)), ("sv", "Tack så mycket för hjälpen!", Some(Thanks)), ("sv", "Perfekt, tack", Some(Thanks)),
            ("sv", "Det är allt.", Some(Done)), ("sv", "Inget mer, tack.", Some(Done)), ("sv", "Nej tack, det är bra.", Some(No)), ("sv", "Nej, det räcker.", Some(Done)),
            ("sv", "Okej, tack, det var allt för idag, hej då!", Some(Bye)), ("de", "Danke, auf Wiedersehen.", Some(Bye)), ("en", "No, nothing more.", Some(Done)),
            ("en", "No thanks, I'm good.", Some(No)), ("de", "Super, danke, das war's.", Some(Done)), ("fr", "Non merci, c'est bon.", Some(No)), ("es", "Vale, gracias, nada más.", Some(Done)),
            ("ru", "Спасибо, больше ничего.", Some(Done)), ("pl", "Dziękuję, to wszystko.", Some(Done)), ("da", "Nej tak.", Some(No)), ("da", "Mange tak", Some(Thanks)), ("da", "Tak, det er fint.", Some(Thanks)),
            // Praise, a yes, a hello or a request.
            ("sv", "Det är bra.", None), ("sv", "Ja tack.", Some(Yes)), ("sv", "Det var jättebra!", None), ("sv", "Nej.", Some(No)), ("sv", "Okej.", Some(Yes)), ("en", "Great, that's perfect.", None),
            ("de", "Passt, super.", None), ("sv", "Hej!", None), ("fi", "Moikka!", None), ("sv", "Tack, öppna Spotify.", None), ("sv", "Tack, kan du svara honom också?", None),
            ("sv", "Skriv tack för hjälpen", None), ("en", "Yes please", Some(Yes)), ("en", "", None), ("en", "?!", None), ("en", "Windfall", None),
            // One thing in one of their languages and another in the other.
            ("pl da", "Tak.", None), ("pl", "Tak, super!", Some(Yes)), ("da", "OK, tak.", Some(Thanks)), ("ro", "Da, e bine.", Some(Yes)), ("es et", "Vale", None), ("cs", "No", Some(No)),
            // A stop is one in any of them, and nothing beside it changes that.
            ("sv", "Stopp!", Some(Stop)), ("sv", "Stop.", Some(Stop)), ("sv", "Stop, Windfall!", Some(Stop)), ("sv", "Windfall, stoppa det nu är du snäll", Some(Stop)), ("en", "No, no, stop!", Some(Stop)), ("en", "Okay, stop.", Some(Stop)),
            ("en", "never mind, thanks", Some(Stop)), ("ru", "Стоп!", Some(Stop)), ("el", "Σταμάτα!", Some(Stop)), ("en", "stop stop stop", Some(Stop)), ("mt fr", "arrête", Some(Stop)),
            ("en", "Stop the music", None), ("en", "Don't stop", None), ("en", "Stop, don't do that!", Some(Stop)), ("en", "Don't! Stop!", Some(Stop)), ("hu", "Ne, állj le!", Some(Stop)), ("en", "Stop. The music", None), ("en", "Don't", Some(No)), ("en", "Don't undo that", None), ("sv", "Sluta inte", None), ("sv", "Inte bra", None), ("sv", "Ångra inte", None), ("fi", "Älä lopeta", None), ("en", "Stopp", None), ("en", "Shop", None), ("en", "Stops", None), ("en", "bus stop", None), ("en", "Wait for the file", None), ("sv", "Stoppa musiken", None), ("sv", "Avbryt mötet på fredag", None),
            // Taking back.
            ("en", "Undo", Some(Undo)), ("en", "Wait, undo that!", Some(Undo)), ("en", "Please take that back", Some(Undo)), ("sv", "Ångra", Some(Undo)), ("sv", "Nej, ångra det där", Some(Undo)), ("sv", "Ångra det du gjorde", Some(Undo)), ("en", "Undo what you just did", Some(Undo)), ("de", "Mach rückgängig, was du gemacht hast", Some(Undo)), ("sv", "Ångra det senaste jobbet", Some(UndoJob)),
            ("en", "undo the last job", Some(UndoJob)), ("de", "Mach das bitte rückgängig", Some(Undo)), ("de", "Mach das rückgängig, bitte", Some(Undo)), ("en", "undo the last three commits", None), ("en", "yes, undo it", Some(Undo)), ("hu", "Elég!", Some(Stop)), ("hu", "Ennyi elég", None),
            ("en", "That was wrong", Some(Wrong)), ("en", "No, not that one", Some(Wrong)), ("sv", "Nej, det blev fel", Some(Wrong)), ("fr", "Non, pas ça", Some(Wrong)), ("en", "That was wrong of him", None),
            ("en", "Stop listening", Some(Bye)), ("sv", "Sluta lyssna", Some(Bye)), ("en", "Goodbye", Some(Bye)), ("xx", "goodbye", Some(Bye)), ("", "goodbye", Some(Bye)),
        ] {
            let got = meant(said, &of(languages));
            if got != is.map(|m| (m, None)) { wrong.push(format!("{languages}: {said:?} is {got:?} and not {is:?}")); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn answers_to_a_question() {
        let (y, n) = (Some(Some(true)), Some(Some(false)));
        let mut wrong = Vec::new();
        for (languages, yes, said, is) in [
            ("en", "", "Yes.", y), ("en", "", "yes please", y), ("en", "", "Okay, go ahead", y), ("sv", "", "Ja.", y), ("sv", "", "ja, kör", y), ("sv", "", "Ja tack", y), ("sv", "Kör det", "Kör det", y), ("en", "Let it", "Let it", y),
            // Heard with another vowel than was said. A word that is another word is not that.
            ("en", "Send", "Sand.", y), ("en", "", "Sand", None), ("en", "Send", "End", None), ("en", "Send", "Spend", None), ("en", "Buy", "Bay", None), ("en", "Submit", "Sabmet", None), ("en", "Send", "Send it to Karl too", None),
            ("en", "", "No", n), ("sv", "", "nej tack", n), ("en", "", "no thanks", n), ("en", "", "no, that's all", n), ("sv", "", "Ja, men byt till Chrome först", None), ("en", "", "yes it was yesterday", None), ("en", "", "How is it going?", None),
            ("en", "", "Thanks", Some(None)), ("en", "", "Okay, thanks", y), ("en", "", "", None), ("en", "", "Please!", Some(None)), ("de", "", "Bitte?", Some(None)), ("cs", "", "Prosím?", Some(None)), ("de", "", "Ja, bitte", y), ("es", "", "Sí, por favor", y),
            ("da", "", "Tak", Some(None)), ("pl", "", "Tak", y), ("pl da", "", "Tak", y), ("sv", "", "Då", Some(None)), ("sv", "", "Klar", None), ("sv", "", "Okej", y), ("sv", "", "Yes", y),
            ("en", "Delete it", "Yes, delete it", y), ("en", "Delete it", "Delete it, please", y), ("en", "Delete it", "Don't delete it", n), ("en", "Delete it", "Do not delete it please", n), ("sv", "Radera", "Radera inte", n), ("de", "Löschen", "Nicht löschen!", n), ("en", "Delete it", "No, keep it", n), ("en", "Delete it", "Don't keep it", None),
            ("en", "Delete it", "Please don't", n), ("en", "Delete it", "No, not now", n), ("sv", "Radera", "Nej, låt bli", n), ("es", "", "Claro que no", n), ("es", "", "Claro que sí", y), ("fr", "", "Bien sûr que non", n), ("ru", "", "Не надо", n), ("sv", "", "Jo", y),
            ("en", "Delete it", "Don't stop", None), ("en", "Delete it", "Don't delete the first one", None), ("en", "Delete it", "No, delete it", n), ("sv", "Ta bort", "Ta bort", y),
            // These are for the one who hears it, not for the question.
            ("en", "Send", "Stop", None), ("en", "Send", "Undo that", None), ("en", "Send", "Goodbye", None), ("en", "Send", "That's wrong", None), ("en", "Undo it", "Undo it", y),
        ] {
            let got = answer(said, yes, "Keep it", &of(languages)).map(|a| { assert_eq!(a.number, None); a.yes });
            if got != is { wrong.push(format!("{languages}: {said:?} to {yes:?} is {got:?} and not {is:?}")); }
        }
        assert_eq!(answer("Keep it", "Delete it", "Keep it", &[]), Some(Answer { yes: Some(false), number: None }));
        for (languages, said, is) in [
            ("en", "47", Some((None, 47))), ("en", "Forty-seven.", Some((None, 47))), ("en", "47, please.", Some((None, 47))), ("en", "No, 47.", Some((Some(false), 47))), ("en", "No thanks, forty-seven.", Some((Some(false), 47))),
            ("en", "Yes, forty seven.", Some((Some(true), 47))), ("en", "Yes, 83!", Some((Some(true), 83))), ("en", "Yes, delete it, sixty-two.", Some((Some(true), 62))), ("en", "Delete it, 62, please.", Some((Some(true), 62))), ("en", "Yes, forty.", Some((Some(true), 40))),
            ("en", "Yes, one hundred forty-seven.", None), ("en", "Set the volume to 47.", None), ("en", "Remind me in forty-seven minutes.", None), ("en", "I said yes to all forty-seven of them.", None), ("pl da", "Tak, 47", Some((Some(true), 47))),
            ("sv", "Ja, fyrtiosju.", Some((Some(true), 47))), ("sv", "Ja, fyrtio sju.", Some((Some(true), 47))), ("de", "Ja, siebenundvierzig.", Some((Some(true), 47))), ("fr", "Oui, quarante-sept.", Some((Some(true), 47))), ("es", "Sí, cuarenta y siete.", Some((Some(true), 47))),
            ("it", "Sì, quarantasette.", Some((Some(true), 47))), ("pl", "Tak, czterdzieści siedem.", Some((Some(true), 47))), ("da", "Ja, syvogfyrre.", Some((Some(true), 47))), ("fi", "Kyllä, neljäkymmentäseitsemän.", Some((Some(true), 47))),
            ("uk", "Так, сорок сім.", Some((Some(true), 47))), ("nl", "Ja, zevenenveertig.", Some((Some(true), 47))), ("el", "Ναι, σαράντα επτά.", Some((Some(true), 47))), ("en", "Yes, 99999999999999999999", None),
        ] {
            let got = answer(said, "Delete it", "Keep it", &of(languages));
            if got != is.map(|(yes, n)| Answer { yes, number: Some(n) }) { wrong.push(format!("{languages}: {said:?} is {got:?} and not {is:?}")); }
        }
        assert_eq!(answer("Ja, radera 2 filer, sextiotre.", "Radera 2 filer", "", &of("sv")), Some(Answer { yes: Some(true), number: Some(63) }));
        assert_eq!(meant("Yes, 47", &[]), Some((Yes, Some(47))));
        assert_eq!(meant("Ja, fyrtiosju", &of("sv")), Some((Yes, Some(47))));
        assert_eq!((meant("47", &[]), meant("Stop, 47", &[])), (None, None));
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn every_phrase_means_what_its_list_says() {
        let mut wrong = Vec::new();
        for (l, (code, ..)) in LANGUAGES.iter().enumerate() {
            let one = vec![code.to_string()];
            for (kind, is) in [("stop", Some(Stop)), ("yes", Some(Yes)), ("no", Some(No)), ("thanks", Some(Thanks)), ("enough", None), ("done", Some(Done)), ("bye", Some(Bye)), ("undo", Some(Undo)), ("last", Some(UndoJob)), ("wrong", Some(Wrong)), ("not", Some(No)), ("polite", None), ("filler", None)] {
                let all = list(l, kind);
                assert!(!all.is_empty() || kind == "not", "{code} has no {kind}");
                for p in all {
                    let got = meant(p, &one).map(|m| m.0);
                    // "Fine" is a yes and praise in one, and "no" may be small talk where English has it for a no.
                    if got != is && !(is.is_none() && matches!(got, Some(Yes | No))) { wrong.push(format!("{code}: {p:?} ({kind}) is {got:?}")); }
                    if kind == "stop" && meant(&p.to_uppercase(), &all_of(code)).map(|m| m.0) != Some(Stop) { wrong.push(format!("{code}: {p:?} is no stop when everything else is spoken too")); }
                }
            }
            for p in list(l, "enough") {
                let (thanks, no) = (list(l, "thanks")[0], list(l, "no")[0]);
                if !matches!(meant(&format!("{thanks}, {p}"), &one), Some((Thanks | Done | No, _))) { wrong.push(format!("{code}: {thanks}, {p}")); }
                if !matches!(meant(&format!("{no}, {p}"), &one), Some((No | Done, _))) { wrong.push(format!("{code}: {no}, {p}")); }
            }
        }
        assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
    fn all_of(first: &str) -> Vec<String> { std::iter::once(first.to_string()).chain(all()).collect() }

    #[test]
    fn plain_leaves_what_was_asked() {
        for (language, said, is) in [
            ("en", "Could you open my notes, please?", "open my notes"), ("en", "Hey Windfall, open my notes now", "open my notes"), ("en", "Open {x}, please", "open {x}"), ("en", "Thanks!", "thanks"), ("en", "Please", "please"),
            ("sv", "Kan du öppna anteckningarna, tack", "öppna anteckningarna"), ("sv", "Måla   en katt.", "måla en katt"), ("sv", "Snälla öppna min mejl nu", "öppna min mejl"), ("fr", "Peux-tu ouvrir mes notes s’il te plaît ?", "ouvrir mes notes"),
            ("de", "Öffne bitte die Notizen", "öffne bitte die notizen"), ("en", "", ""), ("en", "?", ""), ("xx", "Open it", "open it"),
        ] { assert_eq!(plain(said, language), is, "{said}"); }
    }

    #[test]
    fn it_does_not_hold_anybody_up() {
        let clock = std::time::Instant::now();
        meant("nothing of the kind", &all());
        println!("all languages for the first time: {:?}", clock.elapsed());
        for said in ["super super super super super super super super super super super hello", "ok ok ok ok ok ok ok ok ok ok ok ok", "Nej tack, det var allt för idag", "Remind me to call them at four tomorrow"] {
            let clock = std::time::Instant::now();
            for _ in 0..200 { std::hint::black_box((meant(said, &all()), meant(said, &of("sv en")))); }
            println!("{said:?}: {:?} in all languages and two", clock.elapsed() / 200);
            assert!(clock.elapsed().as_millis() < 2000);
        }
        let clock = std::time::Instant::now();
        assert_eq!(meant(&"stop ".repeat(100_000), &all()), None);
        println!("a very long one: {:?}", clock.elapsed());
    }
}
