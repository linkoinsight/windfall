//! Which form of a word goes with a number: 1 plik, 2 pliki, 5 plików. The rules are those of the Unicode consortium (CLDR) for whole numbers.
use crate::pack::FORM;
#[cfg(test)]
use crate::pack::FORMS;

/// The place in [`crate::pack::FORMS`].
fn form(language: &str, n: u64) -> usize {
    const ZERO: usize = 0; const ONE: usize = 1; const TWO: usize = 2; const FEW: usize = 3; const MANY: usize = 4; const OTHER: usize = 5;
    let (last, last2) = (n % 10, n % 100);
    let teen = (11..=19).contains(&last2);
    match language {
        "fr" | "pt" if n < 2 => ONE,
        "ru" | "uk" | "pl" | "hr" => match last {
            1 if last2 != 11 && (language != "pl" || n == 1) => ONE,
            2..=4 if !(12..=14).contains(&last2) => FEW,
            _ if language == "hr" => OTHER,
            _ => MANY,
        },
        "cs" | "sk" => match n { 1 => ONE, 2..=4 => FEW, _ => OTHER },
        "sl" => match last2 { 1 => ONE, 2 => TWO, 3 | 4 => FEW, _ => OTHER },
        "lt" => match last { 1 if !teen => ONE, 2..=9 if !teen => FEW, _ => OTHER },
        "lv" => match last { 0 => ZERO, _ if teen => ZERO, 1 => ONE, _ => OTHER },
        "ro" => match n { 1 => ONE, 0 => FEW, _ if (1..=19).contains(&last2) => FEW, _ => OTHER },
        "mt" => match n { 1 => ONE, 2 => TWO, 0 => FEW, _ if (3..=10).contains(&last2) => FEW, _ if teen => MANY, _ => OTHER },
        _ if n == 1 => ONE,
        _ => OTHER,
    }
}

/// Out of a text with one form for each kind of number, the one for this. Without a number, or without that form, it is the last.
pub fn choose<'a>(text: &'a str, language: &str, n: Option<u64>) -> &'a str {
    let Some(forms) = text.strip_prefix(FORM) else { return text };
    let find = |sign: char| forms.split(FORM).find_map(|f| f.strip_prefix(sign));
    let exact = n.and_then(|n| char::from_digit(u32::try_from(n).ok()?, 10)).and_then(find);
    exact.or_else(|| find((b'a' + form(language, n?) as u8) as char)).unwrap_or_else(|| {
        let last = forms.rsplit(FORM).next().unwrap_or_default();
        last.get(1..).unwrap_or_default()
    })
}

/// The number a text is about: whole, however its thousands are divided.
pub fn whole(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}')).collect();
    digits.parse().ok()
}

/// The names of the forms a language needs for whole numbers.
#[cfg(test)]
pub fn forms_of(language: &str) -> Vec<&'static str> {
    let mut all: Vec<usize> = (0..200).map(|n| form(language, n)).collect();
    all.sort_unstable();
    all.dedup();
    all.into_iter().filter_map(|i| FORMS.get(i).copied()).collect()
}

#[cfg(test)]
pub fn name_of(language: &str, n: u64) -> &'static str { FORMS[form(language, n)] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_language_counts_its_own_way() {
        for (language, wanted) in [
            ("en", [(1, "one"), (0, "other"), (2, "other"), (21, "other")]), ("fr", [(0, "one"), (1, "one"), (2, "other"), (100, "other")]),
            ("pl", [(1, "one"), (22, "few"), (12, "many"), (21, "many")]), ("ru", [(21, "one"), (11, "many"), (3, "few"), (0, "many")]),
            ("cs", [(1, "one"), (4, "few"), (5, "other"), (22, "other")]), ("sl", [(101, "one"), (2, "two"), (103, "few"), (5, "other")]),
            ("lv", [(10, "zero"), (11, "zero"), (21, "one"), (2, "other")]), ("lt", [(21, "one"), (11, "other"), (22, "few"), (10, "other")]),
            ("ro", [(1, "one"), (0, "few"), (119, "few"), (20, "other")]), ("mt", [(2, "two"), (10, "few"), (11, "many"), (20, "other")]),
            ("hr", [(21, "one"), (11, "other"), (24, "few"), (5, "other")]), ("uk", [(1, "one"), (111, "many"), (102, "few"), (100, "many")]),
        ] {
            for (n, name) in wanted { assert_eq!(FORMS[form(language, n)], name, "{language} {n}"); }
        }
    }
    #[test]
    fn numbers_as_they_are_written() { assert_eq!((whole("12\u{a0}000"), whole("7"), whole("1.5"), whole("")), (Some(12000), Some(7), None, None)); }
}
