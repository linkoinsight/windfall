//! Comparing words loosely: the phrase that wakes, and what we said ourselves.
use crate::engine::Word;
use wf_base::text::distance;

/// Letters and figures only, small, without accents: a recogniser is not sure of the rest.
pub fn bare(text: &str) -> String {
    let small = text.to_lowercase();
    let wide: Vec<u16> = small.encode_utf16().collect();
    // Windows takes the accents off the letters: "å" becomes "a" and a ring.
    let mut out = vec![0u16; wide.len() * 4 + 8];
    // SAFETY: both pieces are told with their lengths.
    let n = unsafe { windows::Win32::Globalization::FoldStringW(windows::Win32::Globalization::MAP_COMPOSITE, &wide, Some(&mut out)) }.max(0) as usize;
    let split = if n > 0 { String::from_utf16_lossy(&out[..n.min(out.len())]) } else { small };
    split.chars().filter(|c| c.is_alphanumeric()).collect()
}
/// The same for letters that sound alike: which of them is written is chance.
fn sounds(text: &str) -> String {
    let mut out = String::new();
    for c in bare(text).replace("ph", "f").replace("wh", "v").replace("ck", "k").chars() {
        let c = match c { 'w' => 'v', 'y' | 'j' => 'i', 'q' | 'c' => 'k', 'z' => 's', c => c };
        if !out.ends_with(c) { out.push(c); }
    }
    out
}
/// How far two are from each other, 0 to 1 of the longer one.
pub fn apart(a: &str, b: &str) -> f32 { let n = a.chars().count().max(b.chars().count()); if n == 0 { 0.0 } else { distance(a, b) as f32 / n as f32 } }

/// How many of the first words are the phrase, when they are it. `as_heard` is how it was written when it was tried out.
pub fn woken(words: &[Word], phrase: &str, as_heard: &[String]) -> Option<usize> {
    let bare_words: Vec<String> = words.iter().map(|w| sounds(&w.text)).collect();
    let mut best: Option<(usize, f32)> = None;
    for (want, most) in std::iter::once((sounds(phrase), 0.25)).chain(as_heard.iter().map(|h| (sounds(h), 0.2))) {
        let n = want.chars().count();
        // Two letters are in everything that is said.
        if n < 3 { continue; }
        let most = if n < 6 { 0.2 } else { most };
        // Something short may stand before it ("eh, …").
        for from in 0..bare_words.len().min(2) {
            let mut heard = String::new();
            for (k, w) in bare_words.iter().enumerate().skip(from) {
                heard.push_str(w);
                let far = apart(&heard, &want) + from as f32 * 0.05;
                if far <= most && best.is_none_or(|b| far < b.1) { best = Some((k + 1, far)); }
                if heard.chars().count() > n * 2 { break; }
            }
        }
    }
    best.map(|b| b.0)
}
/// The phrase and nothing else. What is taken for it here is answered with silence, so it has to be nearer than what wakes.
pub fn is_all(text: &str, phrase: &str, as_heard: &[String]) -> bool {
    let said = sounds(text);
    !said.is_empty() && std::iter::once(phrase).chain(as_heard.iter().map(String::as_str)).any(|p| apart(&said, &sounds(p)) <= 0.15)
}
/// Where in `words` the new ones begin, when `before` were written last and it is `edge` seconds in. What both readings have decides: an engine can be wrong by half
/// a second about when a word was, and one that stood at the edge would be lost or come twice.
pub fn joint(before: &[String], words: &[Word], edge: f32) -> usize {
    let by_time = words.iter().position(|w| w.at >= edge).unwrap_or(words.len());
    let (old, new): (Vec<String>, Vec<String>) = (before.iter().rev().take(3).map(|w| sounds(w)).collect(), words.iter().map(|w| sounds(&w.text)).collect());
    let same = |i: usize| old.iter().enumerate().zip([1.0, 0.6, 0.4]).filter(|((k, o), _)| i.checked_sub(k + 1).and_then(|n| new.get(n)).is_some_and(|n| apart(o, n) < 0.3)).map(|(_, w)| w).sum::<f32>();
    let mut best = (same(by_time).max(0.4), by_time);
    for i in 1..=words.len() {
        // How far the edge would have to be moved for it. Later weighs double: a word that comes twice is less bad than one that is lost.
        let early = words.get(i).map_or(0.0, |w| edge - w.at).max(0.0);
        let off = early.max(words.get(i - 1).map_or(0.0, |w| w.at - edge) * 2.0);
        let score = same(i) - off;
        if off < 1.0 && score > best.0 { best = (score, i); }
    }
    best.1
}
/// The names that `other` has and `words` has not, put where they were said. The exact engine is worse at names it was told of: it writes what they sound like.
pub fn with_names(mut words: Vec<Word>, other: &[Word], names: &[String]) -> Vec<Word> {
    let bare_of = |w: &[Word]| w.iter().map(|w| bare(&w.text)).collect::<Vec<_>>();
    let theirs = bare_of(other);
    for name in names {
        let want: Vec<String> = name.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
        let is_in = |w: &[String]| (!want.is_empty()).then(|| w.windows(want.len()).position(|w| w == want)).flatten();
        let Some(at) = is_in(&theirs).and_then(|i| other.get(i)).map(|w| w.at) else { continue };
        if is_in(&bare_of(&words)).is_some() { continue; }
        let (sound, mut best) = (sounds(name), None::<(f32, usize, usize)>);
        for from in 0..words.len() {
            if words.get(from).is_none_or(|w| (w.at - at).abs() > 1.0) { continue; }
            let mut heard = String::new();
            for (n, w) in words.iter().skip(from).take(want.len() + 2).enumerate() {
                heard.push_str(&sounds(&w.text));
                let far = apart(&heard, &sound);
                if far < 0.5 && best.is_none_or(|b| far < b.0) { best = Some((far, from, from + n)); }
            }
        }
        let Some((_, from, to)) = best else { continue };
        // The mark after it stays.
        let mark = words.get(to).map_or(String::new(), |w| w.text.chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect());
        if let Some(w) = words.get_mut(from) { w.text = format!("{name}{mark}"); }
        words.drain(from + 1..to + 1);
    }
    words
}
/// Whether it may still become the phrase: what there is of it is how it begins.
pub fn may_become(words: &[Word], phrase: &str) -> bool {
    let (want, heard) = (sounds(phrase), words.iter().map(|w| sounds(&w.text)).collect::<String>());
    let n = heard.chars().count();
    n < want.chars().count() && apart(&heard, &want.chars().take(n).collect::<String>()) <= 0.34
}

/// How many letters a word is from the likest place in a text without spaces.
fn within(word: &str, text: &str) -> usize {
    let (w, t): (Vec<char>, Vec<char>) = (word.chars().collect(), text.chars().collect());
    // The distance to every place at once: it may begin and end anywhere.
    let mut row = vec![0usize; t.len() + 1];
    for (i, a) in w.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, b) in t.iter().enumerate() { let up = row[j + 1]; row[j + 1] = (corner + usize::from(a != b)).min(up + 1).min(row[j] + 1); corner = up; }
    }
    row.into_iter().min().unwrap_or(0)
}
/// Which of these words are not what we are saying ourselves, however unclearly it came back: two that stand together there too are ours, one alone can be chance.
/// `always` come through, unless we say them just now.
pub fn theirs(words: &[Word], ours: &[String], always: &[String]) -> Vec<bool> {
    // What was said a while ago may still be in a long piece, but a stop word only gives way to one that we say just now.
    let join = |o: &[String]| o.iter().map(|o| sounds(o)).collect::<String>();
    let (ours, now) = (join(ours), join(&ours[ours.len().saturating_sub(2)..]));
    let heard: Vec<String> = words.iter().map(|w| sounds(&w.text)).collect();
    let is_ours = |w: &str| within(w, &ours) <= w.chars().count().saturating_sub(3) / 4;
    let mut out = vec![heard.len() != 1 || !is_ours(&heard[0]); heard.len()];
    for i in 1..heard.len() { if is_ours(&heard[i - 1..=i].concat()) { out[i - 1..=i].fill(false); } }
    for a in always {
        let want: Vec<String> = a.split_whitespace().map(sounds).collect();
        if want.is_empty() || within(&want.concat(), &now) == 0 { continue; }
        for i in 0..(heard.len() + 1).saturating_sub(want.len()) { if heard[i..i + want.len()] == want[..] { out[i..i + want.len()].fill(true); } }
    }
    out
}
/// Whether somebody else speaks: said one of `always` and nothing else, and said enough that is not ours.
pub fn is_somebody(words: &[Word], theirs: &[bool], always: &[String]) -> (bool, bool) {
    let (mut left, mut long, mut all, mut n) = (String::new(), 0, 0, 0);
    for (w, t) in words.iter().zip(theirs) { let w = bare(&w.text); let c = w.chars().count(); all += c; if *t { long += c; n += 1; left.push_str(&w); } }
    (!left.is_empty() && always.iter().any(|a| bare(a) == left), n >= 2 && long * 2 >= all)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(t: &str) -> Vec<Word> { t.split(' ').map(|w| Word { text: w.into(), ..Word::default() }).collect() }
    #[test]
    fn the_phrase_is_known_again_and_nothing_else_is() {
        let w = |t: &str, p: &str| woken(&words(t), p, &[]);
        assert_eq!(w("Hej Vindfall, öppna räknaren.", "hej windfall"), Some(2));
        assert_eq!(w("Hejvindfall öppna", "Hej Windfall"), Some(1));
        assert_eq!(w("Eh, hey Windfall!", "hey windfall"), Some(3));
        assert_eq!(w("Allô l'assistant", "allo l’assistant"), Some(2));
        assert_eq!(w("Γεια σου", "γειά σου"), Some(2));
        assert_eq!(w("Hey, will you all come", "hey windfall"), None);
        assert_eq!(w("The wind fell on the hey", "hey windfall"), None);
        assert_eq!(w("Hallo Computer", "computer"), Some(2));
        assert_eq!(w("no", "yo"), None);
        // written quite otherwise, but always the same way
        assert_eq!(woken(&words("Hay winfold what"), "ej uinfål", &["Hay winfold".into()]), Some(2));
        assert!(may_become(&words("Hej vind"), "hej windfall du där") && !may_become(&words("Imorgon"), "hej windfall du där"));
        assert!(woken(&[], "hej windfall", &[]).is_none());
    }
    #[test]
    fn its_name_alone_is_no_request_and_a_request_is_never_its_name() {
        for (t, p) in [("Hey, Windfall.", "hey windfall"), ("Hej Winfall", "hey windfall"), ("Hey wind fall!", "hey windfall"), ("Computer?", "computer")] { assert!(is_all(t, p, &[]), "{t}"); }
        assert!(is_all("Hay winfold", "ej uinfål", &["Hay winfold".into()]));
        for t in ["open computer", "my computer", "restart computer", "lock computer", "Hallo Computer", ""] { assert!(!is_all(t, "computer", &[]), "{t}"); }
        for t in ["my computer", "open computer"] { assert!(!is_all(t, "hey computer", &[]), "{t}"); }
        for t in ["open Windfall", "close Windfall", "Hey Windfall, stop", "Windfall settings"] { assert!(!is_all(t, "hey windfall", &[]), "{t}"); }
        assert!(!is_all("move", "nova", &[]));
    }
    #[test]
    fn what_we_say_ourselves_is_known_again() {
        let ours = ["The invoice from last week is on your desktop,".to_string(), "and I have sent it to the bank.".to_string()];
        let always = ["stop".to_string(), "be quiet".to_string()];
        let who = |t: &str| { let w = words(t); let x = theirs(&w, &ours, &always); let (stop, other) = is_somebody(&w, &x, &always); stop || other };
        for ours in ["The invoice from last week", "invoices from las week is on", "desk top and I", "sent it to the bank", "to the bang", "", "Oh"] { assert!(!who(ours), "{ours}"); }
        for other in ["Stop!", "the invoice stop", "Be quiet", "open the other window", "open the calculator", "week no show me the letter instead"] { assert!(who(other), "{other}"); }
        // One that we say ourselves just now does not count.
        let w = words("say stop");
        let ours = ["You can say stop at any time.".to_string()];
        assert_eq!(is_somebody(&w, &theirs(&w, &ours, &always), &always), (false, false));
    }
    #[test]
    fn two_readings_are_put_together_by_their_words() {
        let at = |t: &str, first: f32| -> Vec<Word> { t.split(' ').enumerate().map(|(i, w)| Word { text: w.into(), at: first + i as f32 * 0.3, sure: 1.0 }).collect() };
        let before: Vec<String> = ["i", "sjutton", "bara"].map(String::from).to_vec();
        // The same words, written with times that are wrong by up to 0.5 s.
        for off in [-0.5f32, -0.2, 0.0, 0.2, 0.5] { assert_eq!(joint(&before, &at("i sjuton bara veckor till", 1.25 + off), 2.0), 3, "{off}"); }
        // Nothing of before is there: the time decides, also with one small word that is alike by chance far off.
        assert_eq!(joint(&before, &at("veckor till dess", 2.1), 2.0), 0);
        assert_eq!(joint(&before, &at("x y z veckor bara dess", 1.2), 2.0), 3);
        // The same word again and again is counted by the time.
        assert_eq!(joint(&["nej".into(), "nej".into()], &at("nej nej nej nej", 1.2), 2.0), 3);
        assert_eq!((joint(&[], &[], 1.0), joint(&before, &[], 1.0), joint(&[], &at("a b", 0.0), 0.0)), (0, 0, 0));
    }
    #[test]
    fn a_name_that_one_engine_knew_goes_into_what_the_other_wrote() {
        let names = ["Tavendra".to_string(), "Pim van der Hoeck".to_string(), "Mail".to_string()];
        let put = |exact: &str, small: &str| with_names(words(exact), &words(small), &names).into_iter().map(|w| w.text).collect::<Vec<_>>().join(" ");
        assert_eq!(put("Switch to Ta Vendra, please.", "switch to Tavendra please"), "Switch to Tavendra, please.");
        assert_eq!(put("Write to Pim fan der Hook!", "write to Pim van der Hoeck"), "Write to Pim van der Hoeck!");
        // Nothing there sounds like it, it is there already, or nobody wrote it.
        assert_eq!(put("Switch to the other one.", "switch to Tavendra"), "Switch to the other one.");
        assert_eq!(put("Open tavendra.", "open Tavendra"), "Open tavendra.");
        assert_eq!(put("Open the male.", "open the male"), "Open the male.");
        assert_eq!((put("", "Tavendra"), put("x", "")), ("".into(), "x".into()));
    }
    #[test]
    fn accents_fall_off() { assert_eq!((bare("Överåt, É!").as_str(), bare("Łódź 5").as_str()), ("overate", "łodz5")); }
}
