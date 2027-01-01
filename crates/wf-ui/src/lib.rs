//! Everything that is shown: the leaf at the top of the screen with what it unfolds to, the ring, the line to write in, the tray, the window
//! with the settings, and the installer. One thread, drawn by ourselves (Direct2D), no web page, no framework.
//!
//! It decides nothing. What is to be seen is handed to it, and what the person does comes back as [`Did`]. Every sentence is given to it in
//! the person's language; no words for people stand in this crate.
mod access;
mod board;
mod capsule;
mod cover;
mod face;
mod field;
mod gfx;
mod guide;
mod host;
mod kit;
mod look;
mod mark;
mod md;
mod menu;
mod pages;
mod place;
mod run;
mod stage;
#[cfg(test)]
mod still;
mod tray;
mod win;
pub use win::when_windows_ends;
mod window;

use wf_base::shape::Rect;

/// What the leaf shows. One at a time; which may cover which is known here (a question covers all, an answer is not covered by a remark, what
/// was covered comes back). A line and a card stay for as long as they take to read, also when `Rest` is told; an empty one takes away what is up.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Face {
    /// Nothing, or the small leaf when the person wants it to stay.
    #[default] Rest,
    Listening { /** As heard so far; the first `sure` letters are final. */ text: String, sure: usize, hint: String },
    /// `doing` is what goes on now, `done` what was done before it, newest last, `remark` what the assistant says meanwhile.
    Working { doing: String, done: Vec<Step>, remark: String, whose_turn: String },
    /// One line with a sign.
    Line { sign: Sign, text: String, button: Option<Button>, /** 0 is as long as it takes to read; `f32::INFINITY` until something else is said. */ seconds: f32 },
    Card(Card),
    Question(Question),
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step { pub text: String, pub sign: Sign }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sign { #[default] None, Done, /** Done, but nobody saw it. */ Unsure, Trouble, Undone, Time, /** Everything stands still until they say otherwise. */ Paused }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Button { pub id: String, pub text: String, pub is_first: bool }
/// `text` is the simple Markdown assistants write: paragraphs, lists, bold, code, links, tables.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card { pub title: String, pub text: String, pub buttons: Vec<Button>, pub picture: Option<Vec<u8>>, /** 0 is as long as it takes to read. */ pub seconds: f32, /** A line below it to answer in, with this hint. */ pub reply: Option<String> }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Question {
    pub title: String, /** What it is about, word for word: recipient, sum, file names, the command. */ pub about: Vec<String>, pub note: String, pub yes: Button, pub no: Button, pub more: Vec<Button>,
    /// It cannot be undone, or costs money.
    pub is_serious: bool, pub picture: Option<Vec<u8>>, pub hint: String, pub seconds: f32,
    /// What it is about is a command, a path or an address: every sign is as wide, as in a terminal.
    pub is_exact: bool,
    /// Where the thing is, so that it is ringed.
    pub at: Option<Rect>,
}

/// A ring round something, with words, one or several steps.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ring { pub at: Rect, pub text: String, pub is_later: bool }

/// The window. Built from what it is given, so that a new setting is a line where the settings are and nothing here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pane { pub id: String, pub title: String, /** One of the signs in Windows' own icon font; none when it is empty. */ pub glyph: Option<char>, pub rows: Vec<Row> }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row { pub id: String, pub title: String, pub note: String, pub is_new: bool, /** Under a heading, folded until it is opened. */ pub under: String, pub control: Control, /** More to find it by. */ pub words: String }
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Control { #[default] None, Switch(bool), Choice { options: Vec<(String, String)>, chosen: String }, /** Several of them, and what the line to look for one says. */ Many { options: Vec<Pick>, find: String }, Text { value: String, hint: String }, Keys(String), Buttons(Vec<Button>), Progress(f32), /** Lines with a time, a text, and what can be done with them. */ Items(Vec<Item>) }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pick { pub id: String, pub title: String, pub note: String, pub on: bool }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item { pub id: String, pub title: String, pub note: String, pub when: String, pub sign: Sign, pub buttons: Vec<Button>, pub more: String }

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrayItem { pub id: String, pub text: String, pub ticked: Option<bool>, pub under: Vec<TrayItem> }

/// The installer's one page: what it is, the languages (those of this computer already chosen), one button, and how far it has come.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Setup { pub title: String, pub text: String, pub languages: Vec<Pick>, pub total: String, pub button: Button, pub progress: Option<f32>, pub trouble: Option<String>, pub find: String }

#[derive(Debug, Clone, PartialEq)]
pub enum Did {
    /// The leaf was pressed: begin to listen, or end it.
    Leaf, Stop,
    /// An answer or a line was closed by them.
    Close,
    /// A button of a card or a line. What it stood on is gone.
    Button(String),
    /// The id of the button that was pressed on a question, so that an answer is never taken for the answer to another.
    Yes(String), No(String), /** "all" and the like. */ More(String),
    /// Nobody answered in time: the id of its no. The question is gone, and it is a no.
    Unanswered(String),
    /// They want to write instead of speaking: `write_line` is waited for.
    Write, Wrote(String),
    /// The line was closed, and nothing was written.
    LineClosed,
    Copied, Link(String), Set { row: String, value: Value }, RowButton { row: String, item: Option<String>, button: String }, Tray(String),
    /// The leaf in the taskbar was pressed.
    TrayPressed,
    /// Somebody pressed what this ring is round.
    RingDone(usize),
    /// It was dragged there: to be given back in `Looks::place`.
    Moved(f32, f32), WindowClosed,
    /// All that are ticked, each time one is.
    Languages(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value { On(bool), /** The id of the one chosen. */ Chosen(String), /** The ids of all that are ticked. */ Ticked(Vec<String>), Text(String), Keys(String) }

#[derive(Debug, Clone, Default)]
pub struct Looks { /** The small leaf stays when nothing goes on. */ pub keep_leaf: bool, pub place: Option<(f32, f32)>, pub in_captures: bool, /** No glass, whatever Windows allows. */ pub is_solid: bool, pub language: String, pub labels: Labels }
/// The few words it needs by itself (names for a screen reader too).
#[derive(Debug, Clone, Default)]
pub struct Labels { pub stop: String, pub close: String, pub copy: String, pub copied: String, pub write_instead: String, pub send: String, /** Hint in the field at the top of the window. */ pub find: String, /** When that finds nothing. */ pub nothing: String, pub press_keys: String }

/// May be used from any thread. Nothing here waits for the drawing.
#[derive(Clone)]
pub struct Ui { shared: std::sync::Arc<run::Shared> }
impl Ui {
    /// `tell` is called on the thread that draws, so it hands on and comes back at once.
    pub fn start(l: Looks, tell: Box<dyn Fn(Did) + Send + Sync>) -> Ui { Ui { shared: run::start(l, tell) } }
    pub fn looks(&self, l: Looks) { self.shared.send(Msg::Looks(Box::new(l))) }
    pub fn show(&self, f: Face) { self.shared.send(Msg::Show(Box::new(f))) }
    /// The question with this yes or no is not to be asked any more.
    pub fn withdraw(&self, id: &str) { self.shared.send(Msg::Withdraw(id.into())) }
    /// They said yes, but not what the question asks for ("Yes, 47"): its hint is pointed out.
    pub fn remind(&self) { self.shared.send(Msg::Remind) }
    /// The answer and the line that are seen, if any: they have said that they are done with them. A question stays.
    pub fn put_away(&self) { self.shared.send(Msg::PutAway) }
    /// The last answer once more, or the one before it when it is up.
    pub fn again(&self) { self.shared.send(Msg::Again) }
    /// What is being made in the background: the leaf stays, with a slow ring round it. Empty for nothing.
    pub fn behind(&self, what: &str) { self.shared.send(Msg::Behind(what.into())) }
    /// 0 to 1, for the moving leaf while somebody speaks.
    pub fn level(&self, v: f32) { self.shared.level(v) }
    /// The line to write in, with this hint. It takes the keyboard and gives it back.
    pub fn write_line(&self, hint: &str, earlier: Vec<String>) { self.shared.send(Msg::Write(hint.into(), earlier)) }
    pub fn close_line(&self) { self.shared.send(Msg::CloseLine) }
    pub fn rings(&self, r: Vec<Ring>) { self.shared.send(Msg::Rings(r)) }
    /// Our own pointer glides there, so that it is seen where something is done.
    pub fn point(&self, x: i32, y: i32) { self.shared.send(Msg::Point(x, y)) }
    /// Something is about to be pressed there: whatever of ours lies over it lets it through, for two seconds at most. False when it does not, because it asks something.
    pub fn make_way(&self, r: Rect) -> bool { self.shared.make_way(r) }
    /// For whoever hears of the mouse before all others: true when the press is ours (a question is asked there) and nobody else is to hear of it. Never waits.
    pub fn press(&self, x: i32, y: i32, is_down: bool) -> bool { self.shared.press(x, y, is_down) }
    /// Opens the window at this pane, or renews what is in it. An empty `open` stays where it is.
    pub fn window(&self, panes: Vec<Pane>, open: &str) { self.shared.send(Msg::Window(panes, open.into())) }
    /// Changes rows in the open window without moving anything else.
    pub fn row(&self, pane: &str, r: Row) { self.shared.send(Msg::Row(pane.into(), Box::new(r))) }
    pub fn close_window(&self) { self.shared.send(Msg::CloseWindow) }
    pub fn setup(&self, s: Setup) { self.shared.send(Msg::Setup(Box::new(s), false)) }
    /// The same page with something new on it, for whoever still has it open.
    pub fn setup_news(&self, s: Setup) { self.shared.send(Msg::Setup(Box::new(s), true)) }
    /// `items` empty takes it away.
    pub fn tray(&self, tip: &str, items: Vec<TrayItem>) { self.shared.send(Msg::Tray(tip.into(), items)) }
    /// Our own windows, so that nobody takes them for the person's.
    pub fn own_windows(&self) -> Vec<isize> { self.shared.windows() }
    /// Everything is taken away. Waits for it, half a second at most.
    pub fn end(&self) { self.shared.end() }
}
use run::Msg;
