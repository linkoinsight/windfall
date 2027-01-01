use wf_eyes::{Change, Control, Kind, Rect, WinId, Window};

/// What a script points at.
#[derive(Debug, Clone)]
pub enum Target {
    /// [12] in the last reading.
    Number(u32),
    /// By what stands on it, in the language it stands there: "Save", "File > Export". The whole name, else its beginning, whole words only.
    /// Never something in the middle of it: measured, that pressed the wrong thing in 9 of 12.
    Name(String),
    Control(Box<Control>),
    /// A place on the screen.
    Place(i32, i32),
}

/// How to look for it.
#[derive(Debug, Clone, Default)]
pub struct Look {
    pub kind: Option<Kind>,
    /// The window it is in; else the one in front, and what lies over it.
    pub window: Option<WinId>,
    /// It lies in something with this name: a group, a row, a list, a dialog.
    pub inside: Option<String>,
    /// Which of several with the same name, from 1. Without it several are an error.
    pub nth: Option<u32>,
    pub patience: std::time::Duration,
    /// Also what is switched off, or out of sight and cannot be brought into view.
    pub any: bool,
    /// Only whether it is there: nothing is scrolled, opened or brought into view for it.
    pub still: bool,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub control: Option<Control>, pub window: Window,
    /// Where it would be pressed.
    pub at: (i32, i32),
    /// The question or heading it stands under, for whoever judges it: "Pay 1 284 kr to Vattenfall?"
    pub around: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Button { #[default] Left, Right, Middle }
#[derive(Debug, Clone, Default)]
pub struct Click { pub button: Button, /** 1 when 0. */ pub times: u8, /** "ctrl", "shift". */ pub with: Vec<String>, /** Press and hold so many milliseconds. */ pub hold: u32, /** Where in it, 0 to 1. */ pub at: Option<(f32, f32)>, /** Only with the real mouse. */ pub real: bool, /** It may send, pay or delete: tried in one way only, and never again when nothing is seen to come of it. */ pub once: bool }
#[derive(Debug, Clone, Default)]
pub struct Write { /** Take away what is there first. */ pub clear: bool, /** Press Enter after the text was seen. */ pub enter: bool }
/// What had the keyboard when it was judged whether something may be written there, for [`crate::Hands::write_here`]. `control` is None when the
/// window did not say.
#[derive(Debug, Clone)]
pub struct Judged { pub window: WinId, pub control: Option<Box<Control>> }
#[derive(Debug, Clone, Default)]
pub struct Set { /** Press Enter after the value was seen. */ pub enter: bool, pub once: bool }
#[derive(Debug, Clone, Default)]
pub struct Keys { pub keys: String, /** 1 when 0. */ pub times: u32, /** For a window that is not in front. */ pub window: Option<WinId> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way { Up, Down, Left, Right, Start, End }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place { Left, Right, Top, Bottom, TopLeft, TopRight, BottomLeft, BottomRight, Middle, Max, Min, Usual, At(Rect), /** On the next screen. */ NextScreen }

/// What came of it.
#[derive(Debug, Clone)]
pub struct Done { pub seen: Seen, /** In a few English words, for the model: "pressed Save; the window 'Save as' opened". */ pub what: String, pub change: Change, /** What was there before, when it can be put back. */ pub before: Option<Before> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen { /** It was read back, or something it caused was seen. */ Yes, /** It was watched, and nothing came of it. */ Nothing, /** Nobody can say. */ Unknown }
/// Given to [`crate::Hands::put_back`].
#[derive(Debug, Clone)]
pub enum Before { /** The text of a field, how a box was ticked, what was chosen, as [`crate::Hands::set`] takes it. */ Control { control: Box<Control>, value: String }, /** Where a window stood. */ Window { id: WinId, rect: Rect, size: wf_eyes::Size } }

/// Why it was not done, in one line that says how to go on. `kind` is for the program, `why` for the model.
#[derive(Debug, Clone)]
pub struct Trouble { pub kind: Snag, pub why: String }
impl std::fmt::Display for Trouble { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.why) } }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snag { NotThere, Several, SwitchedOff, Covered, Private, Secret, OutOfReach, ShutOut, Stuck, Stopped, TookOver, Refused, WrongUse, Failed }

/// Something that can be opened.
#[derive(Debug, Clone, PartialEq)]
pub enum Openable {
    /// A program from the Start menu, by its identity there, with the name people see.
    Program { id: String, name: String }, File(std::path::PathBuf), Folder(std::path::PathBuf), Address(String), /** ms-settings: and other addresses Windows itself takes. */ Uri(String), Window(WinId, String),
    /// An address, a file or a folder in a program that is named with it: "msedge https://example.com", "code C:\\work". `exe` is the whole path of the program.
    With { exe: std::path::PathBuf, name: String, what: String },
}

/// What the person did with their own hands. A double press of the key to speak is two pairs of down and up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand { /** The key to speak went down, and up. */ SpeakDown, SpeakUp, /** The key for writing. */ Write, /** Esc, once: what is shown can go. */ Esc, /** Esc twice. */ Stop, TookOver, /** Touched something again after five minutes away. */ Back }
/// `speak` and `write` as the person writes them: "Ctrl+Space", "F9", "right ctrl", "ctrl+win" (held a moment). 0 is the usual: 900 ms and 16 pixels.
#[derive(Debug, Clone, Default)]
pub struct Shortcuts { pub speak: String, pub write: String, pub esc_twice_ms: u32, pub moved_px: i32 }
