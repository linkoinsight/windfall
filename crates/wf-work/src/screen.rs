//! The screen as a script needs it. The real one is `wf-eyes` and `wf-hands`; the tests have a make-believe one.
use std::sync::Arc;
use std::time::Duration;
use wf_base::stop::Stop;
use wf_eyes::*;
use wf_hands::{Before, Click, Done, Found, Hands, Keys, Look, Openable, Place, Set, Target, Trouble, Way, Write};

type Tried<T> = Result<T, Trouble>;

pub trait Screen {
    fn windows(&self) -> Vec<Window>;
    fn front(&self) -> Option<Window>;
    fn window(&self, id: WinId) -> Option<Window>;
    /// What the icons of the desktop lie in.
    fn desktop(&self) -> Option<Window>;
    fn shut_out(&self) -> Option<ShutOut>;
    fn scene(&self, id: WinId, patience: Duration, stop: &Stop) -> Result<Arc<Scene>, Blind>;
    fn known(&self) -> Option<Arc<Scene>>;
    fn get_ready(&self);
    fn again(&self, c: &Control) -> Option<Control>;
    fn focus(&self) -> Option<Control>;
    /// What the mouse is on.
    fn pointed(&self) -> Option<Control>;
    fn marked_text(&self) -> Option<String>;
    fn text(&self, of: Of, most: usize, stop: &Stop) -> Result<String, Blind>;
    fn picture(&self, s: Shot, stop: &Stop) -> Result<Picture, Blind>;
    /// Begins to watch now. The function waits until something has changed since, or the time is over.
    fn watch(&self) -> Box<dyn Fn(Duration, &Stop) -> bool + '_>;
    fn settings(&self, private: Private, own: Vec<WinId>);

    fn find(&self, t: &Target, how: &Look, stop: &Stop) -> Tried<Found>;
    fn find_all(&self, t: &Target, how: &Look, stop: &Stop) -> Vec<Found>;
    fn click(&self, f: &Found, how: &Click, stop: &Stop) -> Tried<Done>;
    fn write(&self, text: &str, into: Option<&Found>, how: &Write, stop: &Stop) -> Tried<Done>;
    fn set(&self, f: &Found, value: &str, how: &Set, stop: &Stop) -> Tried<Done>;
    fn keys(&self, k: &Keys, stop: &Stop) -> Tried<Done>;
    /// What was seen of the last keys only afterwards.
    fn came_late(&self, _most: Duration, _stop: &Stop) -> Option<String> { None }
    /// What was written into something that had only just opened, when it did not last: written once more, or not to be had there.
    fn still_stands(&self, _most: Duration, _stop: &Stop) -> Option<Done> { None }
    fn hover(&self, f: &Found, stop: &Stop) -> Tried<Done>;
    fn scroll(&self, at: Option<&Found>, way: Way, notches: f64, stop: &Stop) -> Tried<Done>;
    fn drag(&self, from: &Found, to: &Found, stop: &Stop) -> Tried<Done>;
    fn draw(&self, places: &[(i32, i32)], stop: &Stop) -> Tried<Done>;
    fn what_is(&self, name: &str) -> Vec<Openable>;
    fn open(&self, o: &Openable, stop: &Stop) -> Tried<(Done, Option<Window>)>;
    fn bring_forward(&self, id: WinId, stop: &Stop) -> Tried<Done>;
    fn place(&self, id: WinId, p: Place, stop: &Stop) -> Tried<Done>;
    fn close(&self, id: WinId, stop: &Stop) -> Tried<Done>;
    fn put_back(&self, b: &Before, stop: &Stop) -> Tried<Done>;
    fn clipboard(&self) -> Option<String>;
    fn put_on_clipboard(&self, text: &str) -> Tried<()>;
}

pub struct Real { pub eyes: Eyes, pub hands: Hands }

impl Screen for Real {
    fn windows(&self) -> Vec<Window> { self.eyes.windows() }
    fn front(&self) -> Option<Window> { self.eyes.front() }
    fn window(&self, id: WinId) -> Option<Window> { self.eyes.window(id) }
    fn desktop(&self) -> Option<Window> { self.eyes.desktop() }
    fn shut_out(&self) -> Option<ShutOut> { self.eyes.shut_out() }
    fn scene(&self, id: WinId, patience: Duration, stop: &Stop) -> Result<Arc<Scene>, Blind> { self.eyes.scene(id, patience, stop) }
    fn known(&self) -> Option<Arc<Scene>> { self.eyes.known() }
    fn get_ready(&self) { self.eyes.get_ready() }
    fn again(&self, c: &Control) -> Option<Control> { self.eyes.again(c) }
    fn focus(&self) -> Option<Control> { self.eyes.focus() }
    fn pointed(&self) -> Option<Control> { let (x, y) = crate::facts::mouse(); self.eyes.at(x, y) }
    fn marked_text(&self) -> Option<String> { self.eyes.marked_text(100_000) }
    fn text(&self, of: Of, most: usize, stop: &Stop) -> Result<String, Blind> { self.eyes.text(of, most, stop) }
    fn picture(&self, s: Shot, stop: &Stop) -> Result<Picture, Blind> { self.eyes.picture(s, stop) }
    fn watch(&self) -> Box<dyn Fn(Duration, &Stop) -> bool + '_> {
        let w = self.eyes.watch(None);
        Box::new(move |most, stop| w.settle(Duration::from_millis(30), most, stop).is_any())
    }
    fn settings(&self, private: Private, own: Vec<WinId>) { self.eyes.set_private(private); self.eyes.set_own(own); }

    fn find(&self, t: &Target, how: &Look, stop: &Stop) -> Tried<Found> { self.hands.find(t, how, stop) }
    fn find_all(&self, t: &Target, how: &Look, stop: &Stop) -> Vec<Found> { self.hands.find_all(t, how, stop) }
    fn click(&self, f: &Found, how: &Click, stop: &Stop) -> Tried<Done> { self.hands.click(f, how, stop) }
    fn write(&self, text: &str, into: Option<&Found>, how: &Write, stop: &Stop) -> Tried<Done> { self.hands.write(text, into, how, stop) }
    fn set(&self, f: &Found, value: &str, how: &Set, stop: &Stop) -> Tried<Done> { self.hands.set(f, value, how, stop) }
    fn keys(&self, k: &Keys, stop: &Stop) -> Tried<Done> { self.hands.keys(k, stop) }
    fn came_late(&self, most: Duration, stop: &Stop) -> Option<String> { self.hands.came_late(most, stop) }
    fn still_stands(&self, most: Duration, stop: &Stop) -> Option<Done> { self.hands.still_stands(most, stop) }
    fn hover(&self, f: &Found, stop: &Stop) -> Tried<Done> { self.hands.hover(f, stop) }
    fn scroll(&self, at: Option<&Found>, way: Way, notches: f64, stop: &Stop) -> Tried<Done> { self.hands.scroll(at, way, notches, stop) }
    fn drag(&self, from: &Found, to: &Found, stop: &Stop) -> Tried<Done> { self.hands.drag(from, to, stop) }
    fn draw(&self, places: &[(i32, i32)], stop: &Stop) -> Tried<Done> { self.hands.draw(places, stop) }
    fn what_is(&self, name: &str) -> Vec<Openable> { self.hands.what_is(name) }
    fn open(&self, o: &Openable, stop: &Stop) -> Tried<(Done, Option<Window>)> { self.hands.open(o, stop) }
    fn bring_forward(&self, id: WinId, stop: &Stop) -> Tried<Done> { self.hands.bring_forward(id, stop) }
    fn place(&self, id: WinId, p: Place, stop: &Stop) -> Tried<Done> { self.hands.place(id, p, stop) }
    fn close(&self, id: WinId, stop: &Stop) -> Tried<Done> { self.hands.close(id, stop) }
    fn put_back(&self, b: &Before, stop: &Stop) -> Tried<Done> { self.hands.put_back(b, stop) }
    fn clipboard(&self) -> Option<String> { self.hands.clipboard() }
    fn put_on_clipboard(&self, text: &str) -> Tried<()> { self.hands.put_on_clipboard(text) }
}
