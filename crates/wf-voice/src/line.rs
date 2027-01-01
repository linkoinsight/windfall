//! What the app and the ear say to each other: one JSON object on each line.
use crate::{Heard, Ill, Listen, Ways};
use wf_base::json::Json;
use wf_base::obj;

#[derive(Debug, Clone, PartialEq)]
pub enum ToEar {
    Ways(Ways), Listen(Listen), Discard, Likely(Vec<String>),
    Say { piece: String, language: Option<String>, last: bool },
    Hush, Quit,
}
/// [`Heard`], and that it is still there: told every two seconds while the microphone is open.
#[derive(Debug, Clone, PartialEq)]
pub enum FromEar { Heard(Heard), Here }

fn list(l: &[String]) -> Json { Json::List(l.iter().map(|s| Json::Str(s.clone())).collect()) }
fn strings(j: &Json) -> Vec<String> { j.list().iter().filter_map(|s| s.str().map(str::to_string)).collect() }
fn some(j: &Json) -> Option<String> { j.str().map(str::to_string) }
/// Two names for each: as it stands on the line, and here.
macro_rules! named { ($t:ident, $to:ident, $from:ident: $($v:ident $n:literal),*) => { fn $to(v: $t) -> &'static str { match v { $($t::$v => $n),* } } fn $from(n: &str) -> Option<$t> { match n { $($n => Some($t::$v),)* _ => None } } } }
named!(Listen, of_listen, to_listen: Off "off", Wake "wake", Phrase "phrase", Talk "talk", Held "held");
named!(Ill, of_ill, to_ill: NoMicrophone "none", NotAllowed "not allowed", Mute "mute", NoPack "no pack", NoVoice "no voice", Other "other");

impl ToEar {
    pub fn line(&self) -> String {
        match self {
            ToEar::Ways(w) => obj! { "do": "ways", "folder": w.folder.to_string_lossy().into_owned(), "languages": list(&w.languages), "wake": w.wake.clone().map_or(Json::Null, Json::Str), "heardAs": list(&w.wake_heard_as), "microphone": w.microphone.clone().map_or(Json::Null, Json::Str), "always": list(&w.always) },
            ToEar::Listen(l) => obj! { "do": "listen", "how": of_listen(*l) },
            ToEar::Discard => obj! { "do": "discard" },
            ToEar::Likely(w) => obj! { "do": "likely", "words": list(w) },
            ToEar::Say { piece, language, last } => obj! { "do": "say", "text": piece.as_str(), "language": language.clone().map_or(Json::Null, Json::Str), "last": *last },
            ToEar::Hush => obj! { "do": "hush" },
            ToEar::Quit => obj! { "do": "quit" },
        }.to_string()
    }
    pub fn read(line: &str) -> Option<ToEar> {
        let j = Json::parse(line).ok()?;
        Some(match j.get("do").text() {
            "ways" => ToEar::Ways(Ways { folder: j.get("folder").text().into(), languages: strings(j.get("languages")), wake: some(j.get("wake")), wake_heard_as: strings(j.get("heardAs")), microphone: some(j.get("microphone")), always: strings(j.get("always")) }),
            "listen" => ToEar::Listen(to_listen(j.get("how").text())?),
            "discard" => ToEar::Discard,
            "likely" => ToEar::Likely(strings(j.get("words"))),
            "say" => ToEar::Say { piece: j.get("text").text().into(), language: some(j.get("language")), last: j.get("last").is_true() },
            "hush" => ToEar::Hush,
            "quit" => ToEar::Quit,
            _ => return None,
        })
    }
}
impl FromEar {
    pub fn line(&self) -> String {
        use Heard::*;
        let FromEar::Heard(h) = self else { return obj! { "is": "here" }.to_string() };
        match h {
            Woken => obj! { "is": "woken" },
            Speaks => obj! { "is": "speaks" },
            SoFar { text, sure } => obj! { "is": "so far", "text": text.as_str(), "sure": *sure as i64 },
            Maybe { text, language } => obj! { "is": "maybe", "text": text.as_str(), "language": language.as_str() },
            GoesOn => obj! { "is": "goes on" },
            Whole { text, language, sure } => obj! { "is": "whole", "text": text.as_str(), "language": language.as_str(), "sure": f64::from(*sure) },
            Level(l) => obj! { "is": "level", "at": (f64::from(*l) * 1000.0).round() / 1000.0 },
            WeSpeak(on) => obj! { "is": "we speak", "on": *on },
            Trouble(i) => obj! { "is": "ill", "how": of_ill(*i) },
            Well => obj! { "is": "well" },
        }.to_string()
    }
    pub fn read(line: &str) -> Option<FromEar> {
        use Heard::*;
        let j = Json::parse(line).ok()?;
        let t = |k: &str| j.get(k).text().to_string();
        let n = |k: &str| j.get(k).num().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
        Some(FromEar::Heard(match j.get("is").text() {
            "here" => return Some(FromEar::Here),
            "woken" => Woken,
            "speaks" => Speaks,
            "so far" => SoFar { text: t("text"), sure: j.get("sure").int().unwrap_or(0).max(0) as usize },
            "maybe" => Maybe { text: t("text"), language: t("language") },
            "goes on" => GoesOn,
            "whole" => Whole { text: t("text"), language: t("language"), sure: n("sure") },
            "level" => Level(n("at")),
            "we speak" => WeSpeak(j.get("on").is_true()),
            "ill" => Trouble(to_ill(j.get("how").text())?),
            "well" => Well,
            _ => return None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_said_arrives_as_it_was() {
        let s = |s: &str| s.to_string();
        let ways = Ways { folder: "C:\\x y\\å".into(), languages: vec![s("sv"), s("en")], wake: Some(s("hej \"du\"")), wake_heard_as: vec![s("hej du")], microphone: None, always: vec![s("stop")] };
        for m in [ToEar::Ways(ways), ToEar::Ways(Ways::default()), ToEar::Discard, ToEar::Likely(vec![s("a\nb")]), ToEar::Say { piece: s("Så.\n"), language: Some(s("sv")), last: true }, ToEar::Say { piece: s("x"), language: None, last: false }, ToEar::Hush, ToEar::Quit]
            .into_iter().chain([Listen::Off, Listen::Wake, Listen::Phrase, Listen::Talk, Listen::Held].map(ToEar::Listen)) { let l = m.line(); assert!(!l.contains('\n')); assert_eq!(ToEar::read(&l), Some(m)); }
        use Heard::*;
        for h in [Woken, Speaks, SoFar { text: s("öppna"), sure: 3 }, Maybe { text: s("x"), language: s("sv") }, GoesOn, Whole { text: s("a\nb"), language: s("en"), sure: 0.5 }, Level(0.125), WeSpeak(true), WeSpeak(false), Well]
            .into_iter().chain([Ill::NoMicrophone, Ill::NotAllowed, Ill::Mute, Ill::NoPack, Ill::NoVoice, Ill::Other].map(Trouble)) { let m = FromEar::Heard(h); let l = m.line(); assert!(!l.contains('\n')); assert_eq!(FromEar::read(&l), Some(m)); }
        assert_eq!(FromEar::read(&FromEar::Here.line()), Some(FromEar::Here));
        assert_eq!((ToEar::read("{\"do\":\"dance\"}"), FromEar::read("rubbish")), (None, None));
    }
}
