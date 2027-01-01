//! What the app and a worker say to each other: one JSON object on each line.
use wf_base::json::Json;
use wf_base::obj;

/// What a script may do and for whom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Given {
    /// Names last from one script to the next for as long as this is the same.
    pub talk: String,
    /// One for each request of the person's; what is kept for taking back belongs to it.
    pub request: String,
    /// What the person said for it, in their words.
    pub said: String, pub title: String,
    /// "person", "job", "later", "reflex", "app".
    pub who: String,
    /// "tieredLive", "fullLive", "dryRun".
    pub mode: String,
    /// The person may still be speaking: until [`ToWorker::Sure`] comes for this request, nothing is changed.
    pub looking: bool,
    /// The name of the event that stops it.
    pub stop: String,
    /// Where a command runs and what a path without a folder means.
    pub folder: String,
    /// Values the script finds under these names: what fills the gaps of a reflex.
    pub names: Vec<(String, Json)>,
    /// What the assistant was told of the screen last: "s7" for the [`FromWorker::Seen`] with that number, "o12" for the [`FromWorker::Over`] of
    /// that script. Only what is new since then is told. Empty, or one that is no longer known: all of it.
    pub since: String,
}

/// What is wanted of the screen before the assistant is asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look { /** As [`Given::since`]. */ pub since: String, pub most: usize, /** With a picture when fewer controls than this could be read: 0 is never, a large number always. */ pub picture_under: usize }

#[derive(Debug, Clone, PartialEq)]
pub enum ToWorker {
    /// Lists that are the person's: what must not be seen, and our own windows.
    Settings { private: Json, own: Vec<isize>, language: String, /** `facts()` may say what this computer is and how it is doing. */ tells: bool },
    /// Somebody has begun to speak or write: read what is in front.
    GetReady,
    See { n: u64, look: Look },
    Begin { id: u64, given: Given },
    Piece { id: u64, text: String },
    End { id: u64 },
    /// The rest will never come.
    Lost { id: u64 },
    /// The sentence is over, and it was what was taken for it: the scripts of this request may change things, and of no other.
    Sure { request: String },
    Answer { n: u64, with: Json },
    /// The request is over: what was kept is written down.
    Close { request: String },
    /// Takes back what was done for a request: `id` is what [`FromWorker::Kept`] told, if anything of it was kept in files.
    Undo { n: u64, request: String, id: Option<String>, /** The name of the event that stops it. */ stop: String },
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece { Text(String), /** JPEG */ Picture(Vec<u8>) }

/// A question to the person, or something only the app can do. Answered with [`ToWorker::Answer`].
#[derive(Debug, Clone, PartialEq)]
pub struct Asked { pub what: String, pub with: Json }
impl Asked {
    /// The question of the gate, and where the thing it is about stands on the screen.
    pub fn gate(q: &wf_safe::Question, at: Option<wf_base::shape::Rect>) -> Asked {
        let l = |v: &[String]| Json::List(v.iter().map(|s| Json::Str(s.clone())).collect());
        let mut with = obj! { "kind": q.kind.as_str(), "fill": Json::Map(q.fill.iter().map(|(k, v)| (k.clone(), Json::Str(v.clone()))).collect()), "shows": l(&q.shows), "reason": q.reason.as_str(), "why": q.why.as_str(), "press": q.needs_press, "all": q.may_all, "waits": q.waits };
        if let Some(r) = at { with.set("at", Json::List([r.x, r.y, r.w, r.h].iter().map(|v| Json::Int(*v as i64)).collect())); }
        Asked { what: "gate".into(), with }
    }
    /// The same again, for whoever shows it.
    pub fn question(&self) -> wf_safe::Question {
        let t = |k: &str| self.with.get(k).text().to_string();
        wf_safe::Question { kind: t("kind"), fill: self.with.get("fill").entries().iter().map(|(k, v)| (k.clone(), v.text().to_string())).collect(), shows: self.with.get("shows").list().iter().map(|s| s.text().to_string()).collect(), reason: t("reason"), why: t("why"), needs_press: self.with.get("press").is_true(), may_all: self.with.get("all").is_true(), waits: self.with.get("waits").is_true() }
    }
    pub fn at(&self) -> Option<wf_base::shape::Rect> { let l: Vec<i32> = self.with.get("at").list().iter().filter_map(|v| v.int().and_then(|v| i32::try_from(v).ok())).collect(); if let [x, y, w, h] = l[..] { Some(wf_base::shape::Rect { x, y, w, h }) } else { None } }
}

/// The same thing as the person is told of it: one of the texts "act.…" of wf-words ("press"), and what stands in its gap ("Save").
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown { pub act: String, pub on: String, /** So many more like it. */ pub more: u32 }
impl Shown {
    pub fn new(act: &str, on: &str) -> Shown { Shown { act: act.into(), on: wf_base::text::one_line(on, 60), more: 0 } }
    fn json(&self) -> Json { obj! { "act": self.act.as_str(), "on": self.on.as_str(), "more": n(self.more as u64) } }
    fn read(j: &Json) -> Shown { Shown { act: j.get("act").text().into(), on: j.get("on").text().into(), more: ids(j.get("more")) as u32 } }
}
/// Something that could not be put back. `why`: "newer" (somebody has worked on it since), "open" (in a program: `by`, where that is known), "away" (the drive or the computer
/// it is on is not connected: `by`), "later" (it may go another time), "only" (new, and maybe all there is of something that is gone: it stays), "other", and "beside.*" for a document that was laid beside; `what` is its name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Left { pub what: String, pub why: String, pub by: String }
impl Left {
    pub fn new(what: impl Into<String>, why: &str) -> Left { Left { what: what.into(), why: why.into(), by: String::new() } }
    /// A file on a drive that is not there: what they are told is which one to connect.
    pub fn away(what: impl Into<String>, path: &str) -> Left {
        let p = path.trim_start_matches(r"\\?\").replace('/', "\\");
        let p = p.strip_prefix(r"UNC\").map_or(p.clone(), |r| format!(r"\\{r}"));
        let by = match p.strip_prefix(r"\\") { Some(r) => format!(r"\\{}", r.split('\\').take(2).collect::<Vec<_>>().join("\\")), None => p.split('\\').next().unwrap_or("").to_string() };
        Left { by, ..Left::new(what, "away") }
    }
    /// It may go when they ask for it once more.
    pub fn may_pass(&self) -> bool { matches!(self.why.as_str(), "open" | "later" | "away") }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromWorker {
    Ready,
    Seen { n: u64, text: String, picture: Option<Vec<u8>>, window: Json },
    /// Something is about to be done: shown while it goes on. Never what is written, only where. `what` is for the model, and empty for what only looks.
    Doing { id: u64, what: String, shown: Shown },
    /// It was done. `seen` is "yes", "nothing" or "unknown".
    Did { id: u64, what: String, seen: String, shown: Shown },
    /// The last act that nothing was seen of has been seen after all.
    Late { id: u64, what: String },
    /// `aloud`: they asked to hear it, whether or not answers are read to them.
    Say { id: u64, text: String, aloud: bool },
    /// The answer to the person: shown at once, whatever comes after it. Only told when the person has finished speaking, nothing went wrong and
    /// nothing was seen to come to nothing. `unsure`: something in it could not be watched, and that is shown with it.
    Done { id: u64, text: String, unsure: bool },
    Ask { id: u64, n: u64, asked: Asked },
    /// Where our pointer is to be seen.
    Point { x: i32, y: i32 },
    Over { id: u64, parts: Vec<Piece>, /** done() was called and all went well: no further round. */ finished: bool, /** Something went wrong, in one line. */ trouble: Option<String>, acts: u32, /** Something of what was done for this request can be taken back. */ undo: bool },
    /// From now on what is changed for this request is kept under this name: told before the first change, so that it can be taken back also
    /// when this process should end in the middle.
    Keeping { request: String, id: String },
    /// What was kept for a request, or nothing. `lasting`: what was done on the screen and nobody can take back. `windows`: what was done there and can be, for as long as
    /// this process lives. Both only to name them when somebody asks for it to be undone.
    Kept { request: String, id: Option<String>, changes: u32, lasting: Vec<Shown>, windows: Vec<Shown> },
    /// What was taken back, and what could not be, with why.
    Undone { n: u64, back: Vec<String>, not: Vec<Left> },
}

fn ids(j: &Json) -> u64 { j.int().unwrap_or(0).max(0) as u64 }
fn n(v: u64) -> Json { Json::Int(v as i64) }
fn all_shown(v: &[Shown]) -> Json { Json::List(v.iter().map(Shown::json).collect()) }

impl ToWorker {
    pub fn line(&self) -> String {
        use ToWorker::*;
        match self {
            Settings { private, own, language, tells } => obj! { "tells": *tells, "do": "settings", "private": private.clone(), "own": Json::List(own.iter().map(|&w| Json::Int(w as i64)).collect()), "language": language.as_str() },
            GetReady => obj! { "do": "ready" },
            See { n: k, look } => obj! { "do": "see", "n": n(*k), "since": look.since.as_str(), "most": n(look.most as u64), "pictureUnder": n(look.picture_under as u64) },
            Begin { id, given: g } => obj! {
                "do": "begin", "id": n(*id), "talk": g.talk.as_str(), "request": g.request.as_str(), "said": g.said.as_str(), "title": g.title.as_str(), "who": g.who.as_str(), "mode": g.mode.as_str(), "looking": g.looking, "stop": g.stop.as_str(), "folder": g.folder.as_str(), "names": Json::Map(g.names.clone()), "since": g.since.as_str()
            },
            Piece { id, text } => obj! { "do": "piece", "id": n(*id), "text": text.as_str() },
            End { id } => obj! { "do": "end", "id": n(*id) },
            Lost { id } => obj! { "do": "lost", "id": n(*id) },
            Sure { request } => obj! { "do": "sure", "request": request.as_str() },
            Answer { n: k, with } => obj! { "do": "answer", "n": n(*k), "with": with.clone() },
            Close { request } => obj! { "do": "close", "request": request.as_str() },
            Undo { n: k, request, id, stop } => obj! { "do": "undo", "n": n(*k), "request": request.as_str(), "id": id.clone().map_or(Json::Null, Json::Str), "stop": stop.as_str() },
            Quit => obj! { "do": "quit" },
        }.to_string()
    }
    pub fn read(line: &str) -> Option<ToWorker> {
        use ToWorker::*;
        let j = Json::parse(line).ok()?;
        let t = |k: &str| j.get(k).text().to_string();
        let id = ids(j.get("id"));
        Some(match j.get("do").text() {
            "settings" => Settings { private: j.get("private").clone(), own: j.get("own").list().iter().filter_map(|w| w.int().map(|w| w as isize)).collect(), language: t("language"), tells: j.get("tells").is_true() },
            "ready" => GetReady,
            "see" => See { n: ids(j.get("n")), look: Look { since: t("since"), most: ids(j.get("most")) as usize, picture_under: ids(j.get("pictureUnder")) as usize } },
            "begin" => Begin { id, given: Given { talk: t("talk"), request: t("request"), said: t("said"), title: t("title"), who: t("who"), mode: t("mode"), looking: j.get("looking").is_true(), stop: t("stop"), folder: t("folder"), names: j.get("names").entries().to_vec(), since: t("since") } },
            "piece" => Piece { id, text: t("text") },
            "end" => End { id },
            "lost" => Lost { id },
            "sure" => Sure { request: t("request") },
            "answer" => Answer { n: ids(j.get("n")), with: j.get("with").clone() },
            "close" => Close { request: t("request") },
            "undo" => Undo { n: ids(j.get("n")), request: t("request"), id: j.get("id").str().map(str::to_string), stop: t("stop") },
            "quit" => Quit,
            _ => return None,
        })
    }
}

impl FromWorker {
    pub fn line(&self) -> String {
        use FromWorker::*;
        let picture = |p: &Option<Vec<u8>>| p.as_ref().map_or(Json::Null, |p| Json::Str(wf_base::text::base64(p)));
        match self {
            Ready => obj! { "is": "ready" },
            Seen { n: k, text, picture: p, window } => obj! { "is": "seen", "n": n(*k), "text": text.as_str(), "picture": picture(p), "window": window.clone() },
            Doing { id, what, shown } => obj! { "is": "doing", "id": n(*id), "what": what.as_str(), "shown": shown.json() },
            Late { id, what } => obj! { "is": "late", "id": n(*id), "what": what.as_str() },
            Did { id, what, seen, shown } => obj! { "is": "did", "id": n(*id), "what": what.as_str(), "seen": seen.as_str(), "shown": shown.json() },
            Say { id, text, aloud } => obj! { "is": "say", "id": n(*id), "text": text.as_str(), "aloud": *aloud },
            Done { id, text, unsure } => obj! { "is": "done", "id": n(*id), "text": text.as_str(), "unsure": *unsure },
            Ask { id, n: k, asked } => obj! { "is": "ask", "id": n(*id), "n": n(*k), "what": asked.what.as_str(), "with": asked.with.clone() },
            Point { x, y } => obj! { "is": "point", "x": *x, "y": *y },
            Over { id, parts, finished, trouble, acts, undo } => obj! { "undo": *undo,
                "is": "over", "id": n(*id), "finished": *finished, "trouble": trouble.clone().map_or(Json::Null, Json::Str), "acts": n(*acts as u64),
                "parts": Json::List(parts.iter().map(|p| match p { Piece::Text(t) => obj! { "text": t.as_str() }, Piece::Picture(b) => obj! { "picture": wf_base::text::base64(b) } }).collect())
            },
            Keeping { request, id } => obj! { "is": "keeping", "request": request.as_str(), "id": id.as_str() },
            Kept { request, id, changes, lasting, windows } => obj! { "is": "kept", "request": request.as_str(), "id": id.clone().map_or(Json::Null, Json::Str), "changes": n(*changes as u64), "lasting": all_shown(lasting), "windows": all_shown(windows) },
            Undone { n: k, back, not } => { let l = |v: &[String]| Json::List(v.iter().map(|s| Json::Str(s.clone())).collect()); obj! { "is": "undone", "n": n(*k), "back": l(back), "not": Json::List(not.iter().map(|x| obj! { "what": x.what.as_str(), "why": x.why.as_str(), "by": x.by.as_str() }).collect()) } }
        }.to_string()
    }
    pub fn read(line: &str) -> Option<FromWorker> {
        use FromWorker::*;
        let j = Json::parse(line).ok()?;
        let t = |k: &str| j.get(k).text().to_string();
        let id = ids(j.get("id"));
        let bytes = |j: &Json| j.str().and_then(wf_base::text::from_base64);
        Some(match j.get("is").text() {
            "ready" => Ready,
            "seen" => Seen { n: ids(j.get("n")), text: t("text"), picture: bytes(j.get("picture")), window: j.get("window").clone() },
            "doing" => Doing { id, what: t("what"), shown: Shown::read(j.get("shown")) },
            "late" => Late { id, what: t("what") },
            "did" => Did { id, what: t("what"), seen: t("seen"), shown: Shown::read(j.get("shown")) },
            "say" => Say { id, text: t("text"), aloud: j.get("aloud").is_true() },
            "done" => Done { id, text: t("text"), unsure: j.get("unsure").is_true() },
            "ask" => Ask { id, n: ids(j.get("n")), asked: Asked { what: t("what"), with: j.get("with").clone() } },
            "point" => Point { x: j.get("x").int()? as i32, y: j.get("y").int()? as i32 },
            "over" => Over { id, undo: j.get("undo").is_true(), finished: j.get("finished").is_true(), trouble: j.get("trouble").str().map(str::to_string), acts: ids(j.get("acts")) as u32, parts: j.get("parts").list().iter().filter_map(|p| p.get("text").str().map(|t| self::Piece::Text(t.into())).or_else(|| bytes(p.get("picture")).map(self::Piece::Picture))).collect() },
            "keeping" => Keeping { request: t("request"), id: t("id") },
            "kept" => { let l = |k: &str| j.get(k).list().iter().map(Shown::read).collect(); Kept { request: t("request"), id: j.get("id").str().map(str::to_string), changes: ids(j.get("changes")) as u32, lasting: l("lasting"), windows: l("windows") } }
            "undone" => { let l = |k: &str| j.get(k).list().iter().filter_map(|s| s.str().map(str::to_string)).collect(); Undone { n: ids(j.get("n")), back: l("back"), not: j.get("not").list().iter().map(|x| Left { what: x.get("what").text().into(), why: x.get("why").text().into(), by: x.get("by").text().into() }).collect() } }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_said_arrives_as_it_was() {
        let given = Given { talk: "t".into(), request: "r1".into(), said: "öppna \"Paint\"\nnu".into(), title: "x".into(), who: "person".into(), mode: "fullLive".into(), looking: true, stop: "s".into(), folder: "C:\\x".into(), names: vec![("x".into(), Json::Str("å".into())), ("k".into(), Json::Int(5))], since: "s7".into() };
        for m in [
            ToWorker::Settings { private: obj! { "programs": Json::List(vec![]) }, own: vec![5, -7], language: "sv".into(), tells: true }, ToWorker::Settings { private: Json::Null, own: vec![], language: "sv".into(), tells: false }, ToWorker::GetReady, ToWorker::See { n: 3, look: Look { since: "o3".into(), most: 9000, picture_under: 6 } }, ToWorker::Begin { id: 7, given }, ToWorker::Piece { id: 7, text: "open(\"a\")\n".into() }, ToWorker::End { id: 7 },
            ToWorker::Lost { id: 7 }, ToWorker::Sure { request: "r1".into() }, ToWorker::Answer { n: 2, with: Json::Bool(true) }, ToWorker::Close { request: "r1".into() }, ToWorker::Undo { n: 9, request: "r1".into(), id: None, stop: "x".into() }, ToWorker::Quit,
        ] { let l = m.line(); assert!(!l.contains('\n')); assert_eq!(ToWorker::read(&l), Some(m)); }
        for m in [
            FromWorker::Ready, FromWorker::Seen { n: 3, text: "a\nb".into(), picture: Some(vec![0, 255, 7]), window: Json::Null }, FromWorker::Doing { id: 1, what: "x".into(), shown: Shown::new("press", "Save") }, FromWorker::Late { id: 1, what: "x".into() }, FromWorker::Did { id: 1, what: "x".into(), seen: "yes".into(), shown: Shown { act: "move".into(), on: "a.txt".into(), more: 4 } }, FromWorker::Say { id: 1, text: "x".into(), aloud: true }, FromWorker::Done { id: 1, text: "x".into(), unsure: true },
            FromWorker::Ask { id: 1, n: 4, asked: Asked { what: "gate".into(), with: obj! { "a": 1 } } }, FromWorker::Point { x: -5, y: 7 }, FromWorker::Over { id: 1, parts: vec![Piece::Text("t".into()), Piece::Picture(vec![1, 2, 3, 4])], finished: true, trouble: None, acts: 2, undo: true }, FromWorker::Kept { request: "r1".into(), id: Some("k".into()), changes: 3, lasting: vec![Shown::new("draw", "")], windows: vec![Shown::new("set", "Name")] }, FromWorker::Keeping { request: "r1".into(), id: "k".into() }, FromWorker::Undone { n: 9, back: vec!["a".into()], not: vec![Left { by: "Excel".into(), ..Left::new("b", "open") }] },
        ] { let l = m.line(); assert!(!l.contains('\n')); assert_eq!(FromWorker::read(&l), Some(m)); }
        assert_eq!(ToWorker::read("{\"do\":\"dance\"}"), None);
        assert_eq!(FromWorker::read("rubbish"), None);
    }
    #[test]
    fn a_drive_that_is_away_is_named() {
        for (path, by) in [(r"E:\Pictures\a.jpg", "E:"), (r"\\?\E:\a.txt", "E:"), (r"\\nas\home\x\a.txt", r"\\nas\home"), (r"\\?\UNC\nas\home\a.txt", r"\\nas\home")] {
            let l = Left::away("a", path);
            assert_eq!((l.by.as_str(), l.why.as_str(), l.may_pass()), (by, "away", true), "{path}");
        }
    }
}
