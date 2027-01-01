//! What the app shows, hears, says and feels through: the leaf, the ear and the mouth, the keys and the mouse. Behind one surface, so that everything
//! the app decides can be tried without any of them.
use std::time::Duration;
use wf_base::shape::Rect;
use wf_hands::{Guard, Shortcuts};
use wf_ui::{Face, Looks, Pane, Ring, TrayItem, Ui};
use wf_voice::{Listen, Voice, Ways};

pub trait Body {
    fn show(&self, f: Face);
    fn withdraw(&self, id: &str);
    /// The question that stands there blinks: that was not the answer it needs.
    fn remind(&self);
    /// Whatever has been said is put away: an answer or a line.
    fn put_away(&self);
    fn level(&self, v: f32);
    fn looks(&self, l: Looks);
    fn write_line(&self, hint: &str, earlier: Vec<String>);
    fn rings(&self, r: Vec<Ring>);
    fn point(&self, x: i32, y: i32);
    fn window(&self, panes: Vec<Pane>, open: &str);
    fn tray(&self, tip: &str, items: Vec<TrayItem>);
    fn own_windows(&self) -> Vec<isize>;

    fn hears(&self, w: Ways);
    fn listen(&self, l: Listen);
    fn discard(&self);
    fn say(&self, piece: &str, language: Option<&str>, is_last: bool);
    fn hush(&self);
    fn likely(&self, names: Vec<String>);

    fn shortcuts(&self, s: Shortcuts);
    /// How long nobody has touched the mouse or the keyboard.
    fn idle(&self) -> Duration;
    /// With a file, a folder, an address or a page of Windows' settings: as if the person had opened it.
    fn open(&self, what: &str);
    /// Windows' own sound for a reminder.
    fn ring_out(&self);
    fn end(&self);
}

pub struct Real { pub ui: Ui, pub voice: Voice, pub guard: Guard }
impl Body for Real {
    fn show(&self, f: Face) { self.ui.show(f) }
    fn withdraw(&self, id: &str) { self.ui.withdraw(id) }
    fn remind(&self) { self.ui.remind() }
    fn put_away(&self) { self.ui.put_away() }
    fn level(&self, v: f32) { self.ui.level(v) }
    fn looks(&self, l: Looks) { self.ui.looks(l) }
    fn write_line(&self, hint: &str, earlier: Vec<String>) { self.ui.write_line(hint, earlier) }
    fn rings(&self, r: Vec<Ring>) { self.ui.rings(r) }
    fn point(&self, x: i32, y: i32) { self.ui.make_way(Rect::new(x - 2, y - 2, 4, 4)); self.ui.point(x, y) }
    fn window(&self, panes: Vec<Pane>, open: &str) { self.ui.window(panes, open) }
    fn tray(&self, tip: &str, items: Vec<TrayItem>) { self.ui.tray(tip, items) }
    fn own_windows(&self) -> Vec<isize> { self.ui.own_windows() }

    fn hears(&self, w: Ways) { self.voice.set(w) }
    fn listen(&self, l: Listen) { self.voice.listen(l) }
    fn discard(&self) { self.voice.discard() }
    fn say(&self, piece: &str, language: Option<&str>, is_last: bool) { self.voice.say(piece, language, is_last) }
    fn hush(&self) { self.voice.hush() }
    fn likely(&self, names: Vec<String>) { self.voice.likely(names) }

    fn shortcuts(&self, s: Shortcuts) { self.guard.set_shortcuts(s) }
    fn idle(&self) -> Duration { self.guard.idle() }
    fn open(&self, what: &str) { crate::shell::open(what) }
    fn ring_out(&self) { crate::shell::ring_out() }
    /// What is seen goes first: the ear may take half a second, and whoever has pressed Quit would look at us for as long.
    fn end(&self) { self.ui.end(); self.voice.end(); }
}
