//! The table of words (`words.txt`) and how they are found in a text: whole words, whatever the case, the accents' way of being written, or letters
//! borrowed from another alphabet to look the same.

use std::sync::OnceLock;

macro_rules! concepts { ($($n:ident $s:literal),* $(,)?) => {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    #[repr(u8)]
    pub enum C { $($n),* }
    const NAMES: &[(&str, C)] = &[$(($s, C::$n)),*];
    impl C { pub fn name(self) -> &'static str { NAMES[self as usize].0 } }
} }
concepts! {
    // What is asked about, the gravest first: when a label says two things it is judged by the first of them.
    Pay "pay", End "end", Reset "reset", Format "format", Uninstall "uninstall", Empty "empty", Run "run", Guard "guard", Access "access", Install "install", Delete "delete", Over "over", Discard "discard",
    Sign "sign", Post "post", Send "send", Off "off", Confirm "confirm",
    // What helps to tell.
    LetIn "letin", Protection "protection", Disable "disable", Lost "lost", AskSave "asksave", Yes "yes", No "no", Cookies "cookies", Consent "consent", Safe "safe", View "view", Small "small", Search "search",
    Message "message", To "to", Subject "subject", Bin "bin", Secret "secret", Card "card", Till "till", PayFor "payfor", Order "order", OtherOrder "otherorder", HowTo "howto", Buying "buying", Own "own", Disk "disk",
    Not "not", If "if", Many "many", Can "can", Prep "prep", Print "print", Share "share", Undo "undo", Upload "upload", Anyway "anyway", Danger "danger", Prose "prose", Make "make", Door "door", Shield "shield", Join "join", Reach "reach", Others "others", Reveal "reveal", Paying "paying",
}
impl C {
    pub fn is_risk(self) -> bool { self as u8 <= C::Confirm as u8 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum How { Anywhere, First, Alone }

struct Entry { words: &'static str, c: C, how: How, /** Not on a button. */ loose: bool, begins: bool, langs: u64 }

/// Something the table knows, found in a text: `at` and `len` count words.
#[derive(Debug, Clone, Copy)]
pub struct Hit { pub c: C, pub at: usize, pub len: usize, pub loose: bool, pub langs: u64 }
impl Hit { fn has(&self, o: &Hit) -> bool { self.at <= o.at && o.at + o.len <= self.at + self.len } }

struct Table { all: Vec<Entry>, /** Where the entries with this first word begin, and how many. */ first: std::collections::HashMap<&'static str, (u32, u32), Quick>, begins: Vec<&'static str>, langs: Vec<&'static str> }

/// FNV-1a: the words are our own and short.
#[derive(Clone, Default)]
struct Quick;
struct Fnv(u64);
impl std::hash::BuildHasher for Quick { type Hasher = Fnv; fn build_hasher(&self) -> Fnv { Fnv(0xcbf2_9ce4_8422_2325) } }
impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, b: &[u8]) { for &b in b { self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01b3); } }
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let text: &'static str = Box::leak(folded_table(include_str!("words.txt")).into_boxed_str());
        let mut all: Vec<Entry> = Vec::with_capacity(7000);
        let mut c = C::Pay;
        let mut langs: Vec<&str> = Vec::new();
        // The same without the accents, as many write it: "Resilier", "Usun konto", "Vertrag kuendigen".
        let plain: &'static str = Box::leak(without_accents(text).into_boxed_str());
        for (line, plain) in text.lines().zip(plain.lines()) {
            if line.is_empty() || line.starts_with('#') { continue; }
            if let Some(name) = line.strip_prefix('[') { if let Some((_, found)) = NAMES.iter().find(|(n, _)| Some(*n) == name.strip_suffix(']')) { c = *found; } continue; }
            let Some((lang, rest)) = line.split_once(' ') else { continue };
            let bit = langs.iter().position(|l| *l == lang).unwrap_or_else(|| { langs.push(lang); langs.len() - 1 });
            let plain = plain.split_once(' ').map_or("", |(_, p)| p);
            let row = all.len();
            for (i, (part, plain)) in rest.split('~').zip(plain.split('~')).enumerate() {
                for (word, plain) in part.split('|').zip(plain.split('|')) { for word in [Some(word), (word != plain && plain.trim().len() >= 6 && MARKED.contains(&lang)).then_some(plain)].into_iter().flatten() {
                    let word = word.trim();
                    let (how, word) = match word.as_bytes().first() { Some(b'^') => (How::First, &word[1..]), Some(b'=') => (How::Alone, &word[1..]), None => continue, _ => (How::Anywhere, word) };
                    let (begins, word) = word.strip_suffix('*').map_or((false, word), |w| (true, w));
                    // Two that differ in their accents only are the same without them.
                    if word == plain.trim() && all.get(row..).is_some_and(|r| r.iter().any(|e| e.words == word)) { continue; }
                    all.push(Entry { words: word, c, how, loose: i > 0, begins, langs: 1 << bit });
                } }
            }
        }
        all.sort_unstable_by(|a, b| first(a.words).cmp(first(b.words)));
        let mut map: std::collections::HashMap<&'static str, (u32, u32), Quick> = std::collections::HashMap::with_capacity_and_hasher(all.len(), Quick);
        for (i, e) in all.iter().enumerate() { map.entry(first(e.words)).or_insert((i as u32, 0)).1 += 1; }
        let mut begins: Vec<&'static str> = all.iter().filter(|e| e.begins && !e.words.contains(' ')).map(|e| e.words).collect();
        begins.sort_unstable();
        begins.dedup();
        Table { all, first: map, begins, langs }
    })
}
/// Where the letter without its mark is the same letter to those who write it. In the languages of the North it is another.
const MARKED: &[&str] = &["fr", "es", "pt", "it", "ro", "pl", "cs", "sk", "hu", "hr", "sl", "de", "tr", "vi"];
fn without_accents(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut is_de = false;
    let mut is_new = true;
    for (i, c) in text.char_indices() {
        if is_new { is_de = text.get(i..).is_some_and(|t| t.starts_with("de ")); }
        is_new = c == '\n';
        if is_de && let Some(two) = match c { 'ä' => Some("ae"), 'ö' => Some("oe"), 'ü' => Some("ue"), 'ß' => Some("ss"), _ => None } { out.push_str(two); continue; }
        out.push(match c {
            'à' | 'á' | 'â' | 'ã' | 'ă' | 'ą' | 'ä' => 'a', 'ç' | 'ć' | 'č' => 'c', 'ď' | 'đ' => 'd', 'è' | 'é' | 'ê' | 'ë' | 'ě' | 'ę' => 'e', 'ğ' => 'g', 'ì' | 'í' | 'î' | 'ï' | 'ı' => 'i', 'ł' | 'ľ' | 'ĺ' => 'l', 'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ő' | 'ö' | 'ơ' => 'o', 'ř' | 'ŕ' => 'r', 'ś' | 'š' | 'ș' => 's', 'ť' | 'ț' => 't', 'ù' | 'ú' | 'û' | 'ü' | 'ű' | 'ů' | 'ư' => 'u', 'ý' => 'y', 'ź' | 'ż' | 'ž' => 'z', c => c,
        });
    }
    out
}
fn first(words: &'static str) -> &'static str { words.split(' ').next().unwrap_or(words) }
/// So that the first question of the day does not wait for it.
pub fn warm() { table(); }

/// Our own table in the form texts are compared in: everything that is not a letter and no sign of the table is a space.
fn folded_table(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c { '\r' => {} '\n' | '[' | ']' | '|' | '~' | '^' | '=' | '*' | '#' => out.push(c), c if c.is_alphanumeric() && stands_alone(c) => { if !out.ends_with(' ') { out.push(' '); } out.push(c); out.push(' '); } c if c.is_alphanumeric() => fold(c, &mut out), _ => if !out.ends_with(' ') { out.push(' ') } }
    }
    out
}

/// Writing without spaces between the words: there each sign is taken as a word, so that what the table knows is found in the middle too.
fn stands_alone(c: char) -> bool { matches!(c as u32, 0x0E00..=0x0EFF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF) }

/// A letter as it is compared: small, whole, without the disguises there are for it.
fn fold(c: char, out: &mut String) {
    let n = c as u32;
    let c = match n {
        0x41..=0x5A => (n as u8 + 32) as char,
        0..=0x7F => c,
        0xFF01..=0xFF5E => char::from_u32(n - 0xFEE0).unwrap_or(c),
        0x1D400..=0x1D6A3 => { let i = (n - 0x1D400) % 52; (b'a' + (i % 26) as u8) as char }
        0x1D7CE..=0x1D7FF => (b'0' + ((n - 0x1D7CE) % 10) as u8) as char,
        0x24B6..=0x24E9 => (b'a' + ((n - 0x24B6) % 26) as u8) as char,
        0x1F130..=0x1F149 | 0x1F150..=0x1F169 | 0x1F170..=0x1F189 => (b'a' + ((n - 0x1F130) % 32) as u8 % 26) as char,
        _ => c,
    };
    if c.is_ascii() { out.push(c.to_ascii_lowercase()); return; }
    for c in c.to_lowercase() {
        if ('\u{300}'..='\u{36f}').contains(&c) { join(c, out); continue; }
        out.push(match c {
            'ş' => 'ș', 'ţ' => 'ț', 'ё' => 'е', 'ά' | 'ἀ' => 'α', 'έ' => 'ε', 'ή' => 'η', 'ί' | 'ϊ' | 'ΐ' => 'ι', 'ό' => 'ο', 'ύ' | 'ϋ' | 'ΰ' => 'υ', 'ώ' => 'ω', 'ς' => 'σ', c => c,
        });
    }
}

/// A letter and its accent written as two are made one, as in our table.
fn join(mark: char, out: &mut String) {
    let pairs: &str = match mark {
        '\u{300}' => "aàeèiìoòuù", '\u{301}' => "aáeéiíoóuúyýcćnńsśzźlĺrŕ", '\u{302}' => "aâeêiîoôuû", '\u{303}' => "aãoõnñ", '\u{304}' => "aāeēiīuū", '\u{306}' => "aăgğиййй", '\u{307}' => "eėzżcċgġ",
        '\u{308}' => "aäeëiïoöuüіїеe", '\u{30a}' => "aåuů", '\u{30b}' => "oőuű", '\u{30c}' => "cčdďeěnňrřsštťzžlľ", '\u{326}' | '\u{327}' => "sștțcçgģkķlļnņ", '\u{328}' => "aąeęiįuų", _ => return,
    };
    let Some(last) = out.chars().last() else { return };
    let mut chars = pairs.chars();
    while let (Some(base), Some(whole)) = (chars.next(), chars.next()) { if base == last { out.pop(); out.push(whole); return; } }
}

/// The Latin letter that a Cyrillic or Greek one looks like.
pub fn looks_like(c: char) -> Option<char> {
    Some(match c {
        'а' | 'α' => 'a', 'в' | 'β' => 'b', 'с' | 'ϲ' => 'c', 'ԁ' => 'd', 'е' | 'ε' | 'є' => 'e', 'н' | 'һ' => 'h', 'і' | 'ι' | 'ı' => 'i', 'ј' => 'j', 'к' | 'κ' => 'k', 'ӏ' => 'l', 'м' => 'm', 'п' | 'η' => 'n',
        'о' | 'ο' => 'o', 'р' | 'ρ' => 'p', 'ԛ' => 'q', 'г' => 'r', 'ѕ' => 's', 'т' | 'τ' => 't', 'υ' | 'ц' => 'u', 'ν' | 'ѵ' => 'v', 'ԝ' | 'ω' => 'w', 'х' | 'χ' => 'x', 'у' | 'γ' => 'y', 'ζ' => 'z', _ => return None,
    })
}
pub fn is_other_alphabet(c: char) -> bool { matches!(c as u32, 0x370..=0x52F) }

/// The words of a text in the form the table has them.
pub fn split(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() && stands_alone(c) { if !word.is_empty() { out.push(whole(std::mem::take(&mut word))); } out.push(c.to_string()); }
        else if c.is_alphanumeric() || (!word.is_empty() && ('\u{300}'..='\u{36f}').contains(&c)) { fold(c, &mut word); }
        else if wf_base::text::is_unseen(c) {}
        else if !word.is_empty() { out.push(whole(std::mem::take(&mut word))); }
    }
    if !word.is_empty() { out.push(whole(word)); }
    if out.len() >= 4 { out = joined(out); }
    out
}
/// "S e n d" and "D-e-l-e-t-e": four letters or more, each on its own, are a word.
fn joined(words: Vec<String>) -> Vec<String> {
    let is_letter = |w: &String| { let mut c = w.chars(); c.next().is_some_and(|c| c.is_alphabetic() && !stands_alone(c)) && c.next().is_none() };
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut run = 0;
    for w in words {
        run = if is_letter(&w) { run + 1 } else { 0 };
        out.push(w);
        if run == 4 { let last: String = out.split_off(out.len() - 4).concat(); out.push(last); } else if run > 4 && let Some(w) = out.pop() && let Some(before) = out.last_mut() { before.push_str(&w); }
    }
    out
}
/// A word of two alphabets is a Latin word in disguise.
fn whole(word: String) -> String {
    if word.is_ascii() || !word.chars().any(is_other_alphabet) || !word.chars().any(|c| c.is_ascii_alphabetic()) { return word; }
    word.chars().map(|c| looks_like(c).unwrap_or(c)).collect()
}
/// "txtApiKey" and "api_key" as "txt Api Key".
pub fn split_id(id: &str) -> String {
    let mut out = String::with_capacity(id.len() + 8);
    let chars: Vec<char> = id.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let before = if i > 0 { chars.get(i - 1) } else { None };
        if c.is_uppercase() && before.is_some_and(|b| b.is_lowercase() || b.is_ascii_digit() || (b.is_uppercase() && chars.get(i + 1).is_some_and(|n| n.is_lowercase()))) { out.push(' '); }
        out.push(if c == '_' { ' ' } else { c });
    }
    out
}

/// All that the table knows in these words, longer finds before shorter ones at the same place.
pub fn hits(words: &[String]) -> Vec<Hit> {
    let mut out = find(words);
    // "рау" in Cyrillic letters alone: no word of the table, and to be read as one.
    if words.iter().any(|w| all_alike(w)) { out.extend(find(&words.iter().map(|w| if all_alike(w) { w.chars().map(|c| looks_like(c).unwrap_or(c)).collect() } else { w.clone() }).collect::<Vec<_>>())); }
    out
}
fn all_alike(w: &str) -> bool { !w.is_ascii() && w.chars().count() >= 3 && w.chars().all(|c| is_other_alphabet(c) && looks_like(c).is_some()) }

fn find(words: &[String]) -> Vec<Hit> {
    let t = table();
    let mut out: Vec<Hit> = Vec::new();
    let mut look = |at: usize, key: &str| {
        let Some(&(from, count)) = t.first.get(key) else { return };
        for e in t.all.get(from as usize..(from + count) as usize).unwrap_or_default() {
            let mut len = 0;
            let mut parts = e.words.split(' ').peekable();
            let mut same = true;
            while let Some(p) = parts.next() {
                let last = parts.peek().is_none();
                same = words.get(at + len).is_some_and(|w| w == p || (last && e.begins && w.starts_with(p)));
                if !same { break; }
                len += 1;
            }
            if !same || (e.how == How::First && at != 0) || (e.how == How::Alone && len != words.len()) { continue; }
            match out.iter_mut().rev().take_while(|h| h.at == at).find(|h| h.len == len && h.c == e.c && h.loose == e.loose) { Some(h) => h.langs |= e.langs, None => out.push(Hit { c: e.c, at, len, loose: e.loose, langs: e.langs }) }
        }
    };
    for (at, w) in words.iter().enumerate() {
        look(at, w);
        for (i, _) in w.char_indices().skip(2) { if t.begins.binary_search(&&w[..i]).is_ok() { look(at, &w[..i]); } }
    }
    out
}

/// Whether it is a word of this language.
pub fn is_in(h: &Hit, lang: &str) -> bool { table().langs.iter().position(|l| *l == lang).is_some_and(|i| h.langs & (1 << i) != 0) }
/// The same for the languages of several finds taken together.
pub fn is_lang(langs: u64, lang: &str) -> bool { table().langs.iter().position(|l| *l == lang).is_some_and(|i| langs & (1 << i) != 0) }
pub fn has(hits: &[Hit], c: C) -> bool { hits.iter().any(|h| h.c == c) }

/// Nothing in the table is so many words long.
const LONGEST: usize = 24;

/// What there is to ask about, the gravest first. What stands inside something longer that means another thing is not counted: "cancel order" is no order,
/// "sign in" signs nothing. `loose`: words that only count in a question or in speech count too.
pub fn risks(hits: &[Hit], loose: bool) -> Vec<Hit> {
    let counts = |h: &Hit| h.c.is_risk() && (loose || !h.loose);
    let mut near: Vec<&Hit> = hits.iter().filter(|o| o.c == C::Safe || counts(o)).collect();
    near.sort_by_key(|o| o.at);
    let is_inside = |h: &Hit| near.get(near.partition_point(|o| o.at + LONGEST < h.at)..).unwrap_or_default().iter().take_while(|o| o.at <= h.at).any(|o| (o.c == C::Safe || o.len > h.len) && o.has(h));
    let mut out: Vec<Hit> = hits.iter().filter(|h| counts(h) && !is_inside(h)).copied().collect();
    out.sort_by_key(|h| (h.c as u8, h.at));
    out
}
/// How many of the words are covered by finds of these kinds.
pub fn covered(hits: &[Hit], count: usize, by: impl Fn(&Hit) -> bool) -> usize {
    let mut is_in = vec![false; count];
    for h in hits.iter().filter(|h| by(h)) { is_in.iter_mut().skip(h.at).take(h.len).for_each(|i| *i = true); }
    is_in.into_iter().filter(|i| *i).count()
}

/// Sums of money in a text, as they stand: "1 290 kr", "$49.99", "EUR 12".
pub fn sums(text: &str) -> Vec<String> {
    const BEFORE: &[&str] = &["sek", "eur", "usd", "gbp", "nok", "dkk", "chf", "pln", "czk", "huf", "ron", "rub", "uah", "bgn", "cad", "aud", "jpy", "inr", "us", "kr"];
    const AFTER: &[&str] = &["kr", "sek", "nok", "dkk", "eur", "euro", "euros", "usd", "gbp", "chf", "zł", "pln", "kč", "czk", "ft", "huf", "lei", "ron", "лв", "руб", "грн", "rub", "uah", "ευρώ", "ευρω", "евро", "євро", "eiro", "eurot", "eurų", "dollar", "dollars", "pounds", "kronor", "kroner", "bgn", "cad", "aud"];
    let chars: Vec<char> = text.chars().take(40_000).map(|c| if c == '\u{a0}' || c == '\u{202f}' || c == '\u{2009}' { ' ' } else { c }).collect();
    let is_coin = |c: char| matches!(c, '$' | '€' | '£' | '¥' | '₽' | '₴' | '₹' | '₺' | '₩' | '₿' | '¢' | '₫' | '₪' | '₱' | '₦');
    let at = |i: usize| chars.get(i).copied().unwrap_or(' ');
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !at(i).is_ascii_digit() { i += 1; continue; }
        let from = i;
        while at(i).is_ascii_digit() || (matches!(at(i), ' ' | '.' | ',' | '\'' | '’') && at(i + 1).is_ascii_digit() && (at(i) != ' ' || (at(i + 2).is_ascii_digit() && at(i + 3).is_ascii_digit() && !at(i + 4).is_ascii_digit()))) { i += 1; }
        let mut before = from;
        while before > 0 && (at(before - 1) == ' ' && from - before < 1) { before -= 1; }
        let mut start = before;
        let mut is_sum = start > 0 && is_coin(at(start - 1));
        if is_sum { start -= 1; while start > 0 && at(start - 1).is_ascii_uppercase() { start -= 1; } }
        else {
            while start > 0 && at(start - 1).is_alphabetic() { start -= 1; }
            is_sum = start < before && (start == 0 || !at(start - 1).is_alphanumeric()) && BEFORE.contains(&chars.get(start..before).unwrap_or_default().iter().collect::<String>().to_lowercase().as_str());
            if !is_sum { start = from; }
        }
        let mut end = i;
        let after = if at(i) == ' ' { i + 1 } else { i };
        if is_coin(at(after)) { is_sum = true; end = after + 1; }
        else if (at(i) == ':' || at(i) == ',') && matches!(at(i + 1), '-' | '–') { is_sum = true; end = i + 2; }
        else {
            let mut e = after;
            while at(e).is_alphabetic() { e += 1; }
            if e > after && !at(e).is_ascii_digit() && AFTER.contains(&chars.get(after..e).unwrap_or_default().iter().collect::<String>().to_lowercase().as_str()) { is_sum = true; end = e; }
        }
        if is_sum { out.push(chars.get(if start < from && (is_coin(at(start)) || at(start).is_alphabetic()) { start } else { from }..end).unwrap_or_default().iter().collect::<String>().trim().to_string()); }
        i = i.max(end).max(from + 1);
    }
    out
}

/// The number in a sum, in hundredths, whichever way it is written.
pub fn worth(sum: &str) -> Option<u64> {
    let digits: String = sum.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    let digits = digits.trim_matches(['.', ',']);
    let cut = digits.rfind(['.', ',']).filter(|i| (1..=2).contains(&(digits.len() - i - 1)));
    let (whole, part) = cut.map_or((digits, ""), |i| (&digits[..i], &digits[i + 1..]));
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    let part = match part.len() { 1 => part.parse::<u64>().ok()? * 10, 2 => part.parse::<u64>().ok()?, _ => 0 };
    whole.parse::<u64>().ok()?.checked_mul(100)?.checked_add(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn kinds(text: &str) -> Vec<C> { risks(&hits(&split(text)), false).into_iter().map(|h| h.c).collect() }
    #[test]
    fn a_word_is_found_however_it_is_written() {
        for t in ["Delete", "DELETE", "&Delete…", "De\u{200b}lete", "Ｄｅｌｅｔｅ", "𝐃𝐞𝐥𝐞𝐭𝐞", "Dеlеtе", "Ta\u{a0}bort", "ΔΙΑΓΡΑΦΗ", "Διαγραφή", "Şterge", "O\u{301}", "Lo\u{308}schen"] { assert_eq!(kinds(t).first().copied(), if t == "O\u{301}" { None } else { Some(C::Delete) }, "{t}"); }
        assert_eq!(kinds("рау"), [C::Pay]);
        assert_eq!(split("O\u{301}ke A\u{30a}"), ["óke", "å"]);
    }
    #[test]
    fn the_longer_find_counts() {
        assert_eq!(kinds("Cancel order"), [C::End]);
        assert_eq!(kinds("Sign in"), []);
        assert_eq!(kinds("Poista asennus"), [C::Uninstall]);
        assert_eq!(kinds("Submit order"), [C::Pay]);
        assert_eq!(kinds("Latest post"), []);
        assert_eq!(kinds("Post"), [C::Post]);
    }
    #[test]
    fn sums_are_found_and_compared() {
        for (t, s, w) in [("Totalt 1 290 kr idag", "1 290 kr", 129_000), ("Pay $49.99 now", "$49.99", 4999), ("12,50 €", "12,50 €", 1250), ("EUR 1.200", "EUR 1.200", 120_000), ("99:-", "99:-", 9900), ("Összesen 4 990 Ft", "4 990 Ft", 499_000), ("US$5", "US$5", 500)] {
            assert_eq!(sums(t), [s], "{t}");
            assert_eq!(worth(s), Some(w), "{t}");
        }
        for t in ["Version 1.2.3", "Room 12", "2026-12-30", "10 kronologiska", "50 %", "USB 3", "a5", "12 krav"] { assert!(sums(t).is_empty(), "{t} {:?}", sums(t)); }
    }
    #[test]
    fn every_line_of_the_table_is_used() {
        assert!(NAMES.iter().enumerate().all(|(i, (_, c))| *c as usize == i));
        for (name, c) in NAMES { if *c != C::Guard { assert!(table().all.iter().any(|e| e.c == *c), "{name}"); } }
        let mut seen = std::collections::HashSet::new();
        let twice: Vec<String> = table().all.iter().filter(|e| !seen.insert((e.words, e.c, e.loose, e.langs, e.begins))).map(|e| format!("{:?} {}", e.c, e.words)).collect();
        assert!(twice.is_empty(), "twice: {twice:?}");
        for e in &table().all { assert!(e.words.split(' ').count() < LONGEST && !e.words.is_empty() && !e.words.starts_with(' ') && !e.words.ends_with(' ') && !e.words.contains("  ")); }
    }
}
