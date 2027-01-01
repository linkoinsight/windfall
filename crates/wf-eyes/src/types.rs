use std::sync::Arc;
use std::time::{Duration, Instant};

pub type WinId = isize;

pub use wf_base::shape::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size { Usual, Maximised, Minimised }

#[derive(Debug, Clone)]
pub struct Window {
    pub id: WinId, pub title: String,
    /// The file name of its program without the ending, in small letters: "excel".
    pub app: String,
    /// What people call the program: "Microsoft Excel".
    pub app_name: String,
    pub pid: u32, pub thread: u32, pub class: String,
    /// What is seen of it, without the unseen border Windows gives it.
    pub rect: Rect, pub size: Size, pub is_front: bool,
    /// The window it stands over and belongs to, for a dialog.
    pub owner: Option<WinId>,
    /// It holds what must not be seen: a bank, a password manager, a private window of a browser.
    pub is_private: bool,
    /// It runs as administrator, so nothing we send reaches it.
    pub is_out_of_reach: bool,
    pub is_stuck: bool,
    pub is_full_screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutOut { /** "Do you want to allow this app…" */ Permission, Locked, /** A screen of Windows' own that nothing gets into. */ Other }

/// Names as a person would say them, and as the model is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Button, Tick, Radio, Switch, Field, Text, Link, List, ListItem, Combo, Menu, MenuItem, Tab, Tree, TreeItem, Table, Row, Cell, Header, Slider, Spinner, Progress, Picture, Document, Group, Pane, Bar, ScrollBar, Tip, Date, Window, Other,
}
impl Kind {
    pub fn name(self) -> &'static str {
        use Kind::*;
        match self {
            Button => "Button", Tick => "Checkbox", Radio => "Radio", Switch => "Switch", Field => "Field", Text => "Text", Link => "Link", List => "List", ListItem => "Item", Combo => "Dropdown", Menu => "Menu", MenuItem => "MenuItem", Tab => "Tab", Tree => "Tree", TreeItem => "TreeItem", Table => "Table", Row => "Row", Cell => "Cell", Header => "Header",
            Slider => "Slider", Spinner => "Number", Progress => "Progress", Picture => "Image", Document => "Document", Group => "Group", Pane => "Pane", Bar => "Toolbar", ScrollBar => "Scrollbar", Tip => "Tooltip", Date => "Date", Window => "Window", Other => "Control",
        }
    }
}

/// How it is set. What a control does not tell is None.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    pub is_off: bool, pub has_keyboard: bool, pub is_out_of_sight: bool, pub is_read_only: bool,
    /// Never read, never written to, never shown.
    pub is_secret: bool,
    pub ticked: Option<Tri>, pub chosen: Option<bool>, pub open: Option<bool>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tri { No, Yes, Partly }

/// What it can be told to do without the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Can { pub press: bool, pub toggle: bool, pub choose: bool, pub expand: bool, pub set_value: bool, pub set_number: bool, pub scroll: bool, pub scroll_into_view: bool, pub text: bool, pub keyboard: bool, pub default_action: bool }

#[derive(Debug, Clone)]
pub struct Control {
    /// Its number, the same for as long as it is there. 0 for what only says something: texts, pictures, headings.
    pub n: u32,
    pub kind: Kind, pub name: String,
    /// What it holds, cut at 400 characters. Never for a secret one.
    pub value: Option<String>,
    /// A hint, a shortcut or a description, when it says something the name does not.
    pub hint: Option<String>,
    pub state: State, pub can: Can,
    pub rect: Rect, pub window: WinId,
    /// How deep it lies, for telling it with room in front.
    pub depth: u16,
    /// Its place in [`Scene::controls`] of what it lies in.
    pub parent: Option<u32>,
    /// "Win32", "XAML", "WPF", "Chrome" …: how its program is made decides how it is best used.
    pub made_by: Arc<str>, pub class: Arc<str>, pub auto_id: Arc<str>,
    /// How many things a list, table or tree has in all, when it is known and not all of them were read.
    pub count: Option<u32>,
    /// For sliders and number fields: least, most, now.
    pub range: Option<(f64, f64, f64)>,
    pub element: Option<Element>,
}

/// The thing itself in UI Automation. May be used from any thread; whoever asks it something does so through [`crate::Eyes`] or a thread that can be left behind.
#[derive(Clone)]
pub struct Element(pub windows::Win32::UI::Accessibility::IUIAutomationElement);
impl Element { pub fn of(&self) -> &windows::Win32::UI::Accessibility::IUIAutomationElement { &self.0 } }
// SAFETY: all of our threads are in the multithreaded apartment, where these may go from one to the other.
unsafe impl Send for Element {}
unsafe impl Sync for Element {}
impl std::fmt::Debug for Element { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("Element") } }

/// Something that can be scrolled, whether it is told of or not: most are boxes that say nothing.
#[derive(Debug, Clone)]
pub struct Scroller {
    /// The thing itself. Its number is 0 when it is not among the controls.
    pub control: Control,
    /// What lies in it: from this place in [`Scene::controls`] up to the other, without that.
    pub from: usize, pub to: usize,
    /// Up and down, and to the sides. One of them is always true: what holds all it has cannot be scrolled now and is not here.
    pub down: bool, pub across: bool,
}
/// The page that a browser shows, or a program that is made as one.
#[derive(Debug, Clone)]
pub struct Page {
    /// None for a program of its own that is made as a page.
    pub address: Option<String>, pub title: String,
    /// What lies in it: from this place in [`Scene::controls`] up to the other, without that. All else in the window is the browser's own.
    pub from: usize, pub to: usize,
    /// False while it is on its way. The window has its title already then, and nothing of it can be read.
    pub is_there: bool,
}

impl Page { pub(crate) fn to_come() -> Page { Page { address: None, title: String::new(), from: 0, to: 0, is_there: false } } }

/// One reading of a window.
#[derive(Debug, Clone)]
pub struct Scene {
    pub window: Window, pub controls: Vec<Control>,
    /// What can be scrolled in it, the outer ones first.
    pub scrollers: Vec<Scroller>,
    /// None for a window that shows no page.
    pub page: Option<Page>,
    /// False when the time was over before all of it was read.
    pub whole: bool,
    /// The address of the page in it, for a browser.
    pub address: Option<String>,
    pub at: Instant, pub took: Duration,
}
impl Scene {
    pub fn by_number(&self, n: u32) -> Option<&Control> { self.controls.iter().find(|c| c.n == n && n > 0) }
    /// What stands in the page, without the browser's own buttons and tabs. None when the window shows no page, or the page is still on its way.
    pub fn in_page(&self) -> Option<&[Control]> { self.page.as_ref().filter(|p| p.is_there).and_then(|p| self.controls.get(p.from..p.to)) }
    /// Whether the page is still on its way: what is looked for may come with it.
    pub fn awaits_page(&self) -> bool { self.page.as_ref().is_some_and(|p| !p.is_there) }
    /// What can be scrolled and holds the control at this place in [`Scene::controls`], the innermost first.
    pub fn scrollers_of(&self, i: usize) -> impl Iterator<Item = &Scroller> { self.scrollers.iter().rev().filter(move |s| (s.from..s.to).contains(&i)) }
    /// What can be scrolled and lies under this place, the innermost first; before all else what is in a menu or a list that lies over the window.
    pub fn scrollers_at(&self, x: i32, y: i32) -> impl Iterator<Item = &Scroller> { let of = move |over: bool| self.scrollers.iter().rev().filter(move |s| (s.control.window != self.window.id) == over && s.control.rect.has(x, y)); of(true).chain(of(false)) }
    /// The one that takes the most room: what a person means who says only "scroll down".
    pub fn main_scroller(&self) -> Option<&Scroller> { self.scrollers.iter().max_by_key(|s| (s.down, s.control.rect.w as i64 * s.control.rect.h as i64)) }
    /// As a model is told: `[12] Button "Save" (disabled)`, in reading order; what stands side by side shares a line. What comes from the
    /// screen is always between quotation marks. At most so many letters; what matters most is kept, and what was left out is said.
    pub fn told(&self, most: usize) -> String { crate::told::told(self, most) }
    /// Only what is new, gone or another since `before`, when that is shorter.
    pub fn told_since(&self, before: &Scene, most: usize) -> String { crate::told::told_since(self, before, most) }
}

/// Why something cannot be seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blind { Private, Gone, Stuck, OutOfReach, ShutOut(ShutOut), /** Its Stop was set meanwhile. */ Stopped, Failed(String) }

pub enum Of<'a> { Window(WinId), Control(&'a Control) }

/// Which picture. `longest` is how many pixels its longest side may have; None is as it is.
#[derive(Debug, Clone)]
pub struct Shot { pub of: Part, pub longest: Option<u32>, /** Draws the numbers of the last reading on it. */ pub numbers: bool, pub format: Format }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part { Front, Window(WinId), Screen, Rect(Rect) }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format { Jpeg(u8), Png, /** Only the pixels, blue green red and one unused. */ Raw }

#[derive(Debug, Clone)]
pub struct Picture {
    pub bytes: Vec<u8>, pub format: Format, pub w: u32, pub h: u32,
    /// The part of the screen it shows: with this a place in the picture becomes a place on the screen.
    pub of: Rect,
}
impl Picture { pub fn on_screen(&self, x: f64, y: f64) -> (i32, i32) { (self.of.x + (x * self.of.w as f64 / self.w.max(1) as f64).round() as i32, self.of.y + (y * self.of.h as f64 / self.h.max(1) as f64).round() as i32) } }

/// What came of something that was done.
#[derive(Debug, Clone, Default)]
pub struct Change {
    pub opened: Vec<Window>, /** Their titles; of a private one only the program. */ pub closed: Vec<String>, /** Another window is in front now. */ pub front: Option<Window>, pub menu: bool,
    pub title: Option<(String, String)>, pub focus_moved: bool, pub controls: bool,
    /// How much of the picture is another, 0 to 1, and where.
    pub picture: f32, pub place: Option<Rect>,
    /// How long after the watch began the first of it came, and when it was calm.
    pub first: Option<Duration>, pub calm: Option<Duration>,
    /// It could not be watched, so nothing seen means nothing.
    pub blind: bool,
}
impl Change { pub fn is_any(&self) -> bool { self.first.is_some() } }

/// Windows and fields nobody may see. The built-in lists are always added to what the person has set.
#[derive(Debug, Clone, Default)]
pub struct Private { pub programs: Vec<String>, pub titles: Vec<String>, pub fields: Vec<String> }
