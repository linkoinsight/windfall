//! What the packer (build.rs) and the program both have to know.

/// Code, its name in itself, its name in English.
pub const LANGUAGES: [(&str, &str, &str); 26] = [
    ("en", "English", "English"), ("sv", "Svenska", "Swedish"), ("no", "Norsk", "Norwegian"), ("da", "Dansk", "Danish"), ("fi", "Suomi", "Finnish"), ("de", "Deutsch", "German"),
    ("nl", "Nederlands", "Dutch"), ("fr", "Français", "French"), ("es", "Español", "Spanish"), ("pt", "Português", "Portuguese"), ("it", "Italiano", "Italian"), ("ro", "Română", "Romanian"),
    ("pl", "Polski", "Polish"), ("cs", "Čeština", "Czech"), ("sk", "Slovenčina", "Slovak"), ("hu", "Magyar", "Hungarian"), ("hr", "Hrvatski", "Croatian"), ("sl", "Slovenščina", "Slovenian"),
    ("bg", "Български", "Bulgarian"), ("el", "Ελληνικά", "Greek"), ("et", "Eesti", "Estonian"), ("lv", "Latviešu", "Latvian"), ("lt", "Lietuvių", "Lithuanian"), ("ru", "Русский", "Russian"),
    ("uk", "Українська", "Ukrainian"), ("mt", "Malti", "Maltese"),
];

/// Between one text and the next, between one language and the next, and before each form of a number.
pub const ITEM: char = '\u{1}';
pub const PART: char = '\u{2}';
pub const FORM: char = '\u{3}';
/// As the Unicode consortium calls them (CLDR). In the pack they are signs, 'a' to 'f'.
#[allow(dead_code)]
pub const FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];
/// COMPRESS_ALGORITHM_LZMS
pub const WAY: u32 = 5;
/// The lists of `said/said.json`, in this order. Between one phrase and the next stands [`FORM`].
pub const KINDS: [&str; 14] = ["stop", "yes", "no", "thanks", "fine", "enough", "done", "bye", "undo", "last", "wrong", "polite", "filler", "not"];
