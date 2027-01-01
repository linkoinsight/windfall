//! The window with everything in it, and the installer: the same frame, two pages.
use crate::field::Field;
use crate::gfx::R;
use crate::host::{Done, Host};
use crate::kit::*;
use crate::menu::{Menu, What};
use crate::pages::{self, BAR, FIND, Names, State, field_id, row_id};
use crate::run::Env;
use crate::win::{self, Ev, Frame};
use crate::{Control, Did, access, Pane, Row, Setup, Value};
use wf_base::shape::Rect;
use windows::Win32::Foundation::{E_FAIL, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PWSTR, Result, w};

// SAFETY, of the calls in here: a window is named by its handle, and is ours for as long as the `Window` is; a text ends with a zero, and a room goes with its size.

pub enum Page { Panes, Setup(Box<Setup>) }
pub struct Window { pub host: Host, pub state: State, page: Page, names: Names, list: Option<Menu>, is_new: bool, /** They closed it. */ pub is_over: bool, icons: [HICON; 2], at_bar: Option<usize>, /** It asks to be in front until then. */ wants: Option<std::time::Instant> }

/// The names of its buttons are Windows' own, in its language.
fn names() -> Names {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    let user = unsafe { GetModuleHandleW(w!("user32.dll")) }.unwrap_or_default();
    let get = |n: u32, or: &str| {
        let mut b = [0u16; 64];
        let len = unsafe { LoadStringW(Some(user.into()), n, PWSTR(b.as_mut_ptr()), b.len() as i32) }.max(0) as usize;
        let t = String::from_utf16_lossy(b.get(..len).unwrap_or(&[]));
        if t.trim().is_empty() { or.to_string() } else { t }
    };
    Names { least: get(900, "Minimize"), most: get(901, "Maximize"), back: get(903, "Restore"), close: get(905, "Close") }
}
const BUTTONS: [&str; 3] = ["min", "max", "shut"];

impl Window {
    pub fn new(env: &Env, page: Page) -> Result<Window> {
        let _took = wf_base::log::took("ui", "making the window");
        let screen = win::screen_in_use(|h| env.shared.is_ours(h)).ok_or(E_FAIL)?;
        let (s, f) = (screen.scale, env.look.text);
        let is_setup = matches!(page, Page::Setup(_));
        let (w, h) = if is_setup { (560.0 * f.min(1.3), 664.0 * f.min(1.4)) } else { (980.0 * f.min(1.3), 700.0 * f.min(1.3)) };
        let (w, h) = (((w * s) as i32).min(screen.work.w - 16), ((h * s) as i32).min(screen.work.h - 16));
        let at = Rect::new(screen.work.x + (screen.work.w - w) / 2, screen.work.y + (screen.work.h - h) / 2, w, h);
        // Not one with a menu of its own (WS_SYSMENU): for those Windows draws its three buttons behind ours, and through the glass they are seen. `win::menu` shows the menu all the same.
        let style = if is_setup { WS_OVERLAPPED | WS_CAPTION | WS_MINIMIZEBOX } else { WS_OVERLAPPEDWINDOW & !WS_SYSMENU };
        let host = Host::new(env, "Windfall", WS_EX_APPWINDOW, style, at, s)?;
        let icons = [16.0, 32.0].map(|n| crate::tray::leaf(env, (n * s) as i32, None));
        for (i, k) in icons.iter().zip([ICON_SMALL, ICON_BIG]) { unsafe { SendMessageW(host.hwnd, WM_SETICON, Some(WPARAM(k as usize)), Some(LPARAM(i.0 as isize))) }; }
        let mut me = Window { host, state: State { is_active: true, ..Default::default() }, page, names: names(), list: None, is_new: true, is_over: false, icons, at_bar: None, wants: None };
        // The frame has to be known before Windows asks how large the inside of it is.
        me.frame();
        unsafe { SetWindowPos(me.host.hwnd, None, at.x, at.y, at.w, at.h, SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE)? };
        me.host.dress(env, true);
        me.sized();
        Ok(me)
    }
    pub fn show(&mut self, env: &Env) {
        let _took = wf_base::log::took("ui", "showing the window");
        self.is_new = true;
        self.turn(env);
        let h = self.host.hwnd;
        unsafe {
            // The first ShowWindow of a program does what whoever started it asked for, which may be "hidden". This does what it says.
            if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
            let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        }
        self.wants = if win::to_front(h) { None } else { Some(std::time::Instant::now() + std::time::Duration::from_millis(600)) };
    }
    pub fn windows(&self) -> Vec<isize> { let mut v = vec![self.host.hwnd.0 as isize]; v.extend(self.list.iter().map(|l| l.host.hwnd.0 as isize)); v }
    pub fn is_setup(&self) -> bool { matches!(self.page, Page::Setup(_)) }
    pub fn setup(&mut self, s: Setup) { self.page = Page::Setup(Box::new(s)); self.is_new = true; }
    pub fn panes(&mut self, panes: Vec<Pane>, open: &str) {
        if !open.is_empty() && open != self.state.open { self.go(open.into()); }
        if !panes.iter().any(|p| p.id == self.state.open) { self.state.open = panes.first().map(|p| p.id.clone()).unwrap_or_default(); }
        self.state.panes = panes;
        self.renew_texts(None);
        self.is_new = true;
    }
    fn go(&mut self, pane: String) { self.state.open = pane; self.state.find.clear(); self.set_text(id(FIND), ""); self.host.board.scrolls.borrow_mut().remove(&id("content")); }
    pub fn row(&mut self, pane: &str, r: Row) {
        let i = r.id.clone();
        if let Some(p) = self.state.panes.iter_mut().find(|p| p.id == pane) { match p.rows.iter_mut().find(|x| x.id == r.id) { Some(x) => *x = r, None => p.rows.push(r) } }
        self.renew_texts(Some(&i));
        self.is_new = true;
    }
    fn rows(&self) -> impl Iterator<Item = &Row> { self.state.panes.iter().flat_map(|p| &p.rows) }
    /// What the app says a text is, except where somebody is writing now.
    fn renew_texts(&self, only: Option<&str>) {
        for r in self.rows().filter(|r| only.is_none_or(|o| o == r.id)) {
            if let Control::Text { value, .. } = &r.control && let Some(f) = self.host.board.texts.0.borrow().get(&field_id(&r.id)) && !f.has_focus && f.text() != *value { f.set(value); }
        }
    }
    fn set_text(&self, i: Id, t: &str) { if let Some(f) = self.host.board.texts.0.borrow().get(&i) { f.set(t); } }
    pub fn dress(&mut self, env: &Env) {
        self.host.dress(env, true);
        self.shut_list();
        for f in self.host.board.texts.0.borrow_mut().values_mut() { f.dress(self.host.board.scale, &env.look); }
        self.is_new = true;
    }

    fn sized(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetClientRect(self.host.hwnd, &mut r) }.is_err() || r.right <= 0 || r.bottom <= 0 { return; }
        self.host.size = (r.right, r.bottom);
        self.state.is_big = unsafe { IsZoomed(self.host.hwnd).as_bool() };
        self.is_new = true;
    }
    fn frame(&self) {
        let s = self.host.board.scale;
        let there = |i: &str| self.host.board.spot(id(i)).map_or(R::default(), |b| R::new(b.at.x * s, b.at.y * s, b.at.w * s, b.at.h * s));
        let find = there(FIND);
        let holes = if self.is_setup() || find.w <= 0.0 { Vec::new() } else { vec![R::new(find.x - 34.0 * s, find.y - 8.0 * s, find.w + 48.0 * s, find.h + 16.0 * s)] };
        win::frame(self.host.hwnd, Frame { bar: (BAR * s) as i32, buttons: BUTTONS.map(there), holes, scale: s, least: ((520.0 * s) as i32, (420.0 * s) as i32), is_fixed: self.is_setup() });
    }
    fn tree(&self, env: &Env) -> Node {
        let ((w, h), l) = (self.host.size(), &env.looks.labels);
        match &self.page { Page::Panes => pages::window(&self.state, l, &self.names, &env.look, w, h), Page::Setup(s) => pages::setup(s, l, &self.names, &self.state.find, &self.host.board.kit(&env.stage.g, &env.look), w, h) }
    }
    fn refresh(&mut self, env: &Env) {
        self.is_new = false;
        let n = self.tree(env);
        // Every field that is to be seen gets its text the first time it is.
        let mut want = Vec::new();
        fields(&n, &mut want);
        for i in want {
            if self.host.board.texts.0.borrow().contains_key(&i) { continue; }
            let (hint, value) = match (self.rows().find(|r| field_id(&r.id) == i).map(|r| &r.control), &self.page) {
                (Some(Control::Text { value, hint }), _) => (hint.as_str(), value.as_str()),
                (Some(Control::Many { find, .. }), _) => (find.as_str(), ""),
                (None, Page::Setup(s)) => (s.find.as_str(), ""),
                _ => (env.looks.labels.find.as_str(), ""),
            };
            if let Some(f) = Field::new(self.host.hwnd, hint, value, false, self.host.board.scale, &env.look) { self.host.board.texts.0.borrow_mut().insert(i, f); }
        }
        self.host.take(env, n);
        for (i, f) in self.host.board.texts.0.borrow().iter() { if let Some(r) = self.host.board.spot(*i) { let at = self.host.on_screen(r.at); f.place(at.x, at.y); } }
        self.frame();
        access::tell(self.host.hwnd, &self.host.board, self.host.board.scale);
    }
    /// True while something moves.
    pub fn turn(&mut self, env: &Env) -> bool {
        // What is scrolled is somewhere else, so what can be pressed has to be found again.
        self.host.board.step();
        if self.wants.is_some_and(|t| t <= std::time::Instant::now() || win::to_front(self.host.hwnd)) { self.wants = None; }
        if self.is_new { self.refresh(env); }
        self.host.board.tick();
        if self.host.board.is_new { self.host.paint(env); }
        let list = self.list.as_mut().is_some_and(|l| l.turn(env));
        access::follow(self.host.hwnd, &mut self.host.board);
        self.host.board.is_new || list || self.wants.is_some()
    }

    fn focused(&self) -> Option<Id> { self.host.board.texts.0.borrow().iter().find(|(_, f)| f.has_focus).map(|(i, _)| *i) }
    fn focus(&mut self, env: &Env, i: Id) {
        let was = self.focused();
        for (k, f) in self.host.board.texts.0.borrow_mut().iter_mut() { if f.has_focus != (*k == i) { f.focus(*k == i); } }
        if let Some(w) = was.filter(|w| *w != i) { self.written(env, w); }
        self.host.board.is_new = true;
    }
    fn focus_on(&mut self, env: &Env, i: Id) { self.host.board.go_to(i); self.focus(env, i); }
    /// What is written in a row counts when they are done with it.
    fn written(&mut self, env: &Env, i: Id) {
        let Some(t) = self.host.board.texts.0.borrow().get(&i).map(|f| f.text().trim().to_string()) else { return };
        for r in self.state.panes.iter_mut().flat_map(|p| &mut p.rows).filter(|r| field_id(&r.id) == i) { if let Control::Text { value, .. } = &mut r.control && *value != t { value.clone_from(&t); env.tell(Did::Set { row: r.id.clone(), value: Value::Text(t.clone()) }); } }
    }
    /// After each letter: what is looked for is found while it is written.
    fn typed(&mut self) {
        let other: Vec<(Id, String)> = self.host.board.texts.0.borrow().iter().filter(|(_, f)| f.is_other()).map(|(i, f)| (*i, f.text())).collect();
        for (i, t) in other {
            let to_top = |i| { self.host.board.scrolls.borrow_mut().remove(&i); };
            if i == id(FIND) { if self.state.find != t { self.state.find = t; self.is_new = true; to_top(id("content")); to_top(sub(id("languages"), "picks")); } }
            else if let Some(r) = self.state.panes.iter().flat_map(|p| &p.rows).find(|r| field_id(&r.id) == i && matches!(r.control, Control::Many { .. })) { to_top(sub(row_id(&r.id), "picks")); self.state.finds.insert(i, t); self.is_new = true; }
        }
    }

    pub fn hear(&mut self, env: &Env, e: &Ev) {
        if let Some(l) = &mut self.list && l.host.hwnd.0 as isize == e.hwnd {
            let a = if e.msg == win::PRESSED { l.host.board.spot(e.wp as u64).map(|s| s.act.clone()) } else { l.hear(e) };
            if let Some(a) = a { self.chose(env, a); }
            return;
        }
        match e.msg {
            WM_SIZE => { self.sized(); self.turn(env); }
            WM_DPICHANGED => { self.host.board.scale = ((e.wp & 0xFFFF) as f32 / 96.0).clamp(1.0, 5.0); self.sized(); self.dress(env); }
            WM_CLOSE => self.close(env),
            WM_ACTIVATE => { self.state.is_active = e.wp & 0xFFFF != 0; if !self.state.is_active { self.shut_list(); self.no_keys(env); } self.is_new = true; }
            WM_SETFOCUS => { let i = self.host.board.hands.focus; self.focus(env, i); }
            WM_KILLFOCUS => self.focus(env, 0),
            WM_NCMOUSEMOVE | win::WM_NCMOUSELEAVE => { let b = BUTTONS.get(e.wp).filter(|_| e.msg == WM_NCMOUSEMOVE).map_or(0, |b| id(b)); if self.host.board.hands.over != b { self.host.board.hands.over = b; self.host.board.is_new = true; } }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => { self.shut_list(); self.at_bar = (e.wp < 3).then_some(e.wp); self.host.board.hands.press = BUTTONS.get(e.wp).map_or(0, |b| id(b)); self.host.board.is_new = true; }
            WM_NCLBUTTONUP => {
                self.host.board.hands.press = 0;
                self.host.board.is_new = true;
                if self.at_bar.take() == Some(e.wp) { match e.wp { 0 => self.act(env, Act::Minimize), 1 => self.act(env, Act::Maximize), 2 => self.act(env, Act::CloseWindow), _ => {} } }
            }
            win::PRESSED if e.lp == access::REVEAL => self.host.board.reveal(e.wp as u64),
            win::PRESSED if e.lp == access::WRITE => { let i = e.wp as u64; if let Some(t) = access::written(self.host.hwnd, i) { self.set_text(i, &t); self.typed(); if self.focused() != Some(i) { self.written(env, i); } self.is_new = true; } }
            win::PRESSED => if let Some(s) = self.host.board.spot(e.wp as u64).cloned() { if matches!(s.say.role, Role::Edit | Role::Search) { self.focus_on(env, s.id); } else if !s.say.is_off { self.act(env, s.act); } },
            win::FOCUSED => { let i = e.wp as u64; if self.host.board.spot(i).is_some() { self.focus_on(env, i); } }
            _ => {
                if e.msg == WM_LBUTTONDOWN {
                    if self.list.is_some() { self.at_bar = Some(9); }
                    self.shut_list();
                    self.no_keys(env);
                    if self.focused().is_some() { self.focus(env, 0); }
                }
                if e.msg == WM_MOUSEWHEEL { self.shut_list(); }
                match self.host.mouse(e) {
                    // The press that closed the list does not open it again.
                    Done::Act(Act::Open(_)) if self.at_bar.take() == Some(9) => {}
                    Done::Act(a) => self.act(env, a),
                    Done::Write(i) => self.focus(env, i),
                    Done::Nothing => {}
                }
                if e.msg == WM_LBUTTONUP { self.at_bar = None; }
            }
        }
    }
    fn shut_list(&mut self) { if let Some(l) = self.list.take() { l.host.end(); self.state.list = 0; self.is_new = true; } }
    fn chose(&mut self, env: &Env, a: Act) {
        if let Some(l) = &self.list && let (Act::Take(n), What::Choices { row, options, .. }) = (a, &l.what) && let Some((o, _)) = options.get(n) {
            let (row, o) = (row.clone(), o.clone());
            for r in self.state.panes.iter_mut().flat_map(|p| &mut p.rows).filter(|r| r.id == row) { if let Control::Choice { chosen, .. } = &mut r.control { chosen.clone_from(&o); } }
            env.tell(Did::Set { row, value: Value::Chosen(o) });
        }
        self.shut_list();
    }
    fn act(&mut self, env: &Env, a: Act) {
        self.is_new = true;
        let h = self.host.hwnd;
        match a {
            Act::Pane(p) => self.go(p),
            Act::Fold(f) => if !self.state.folds.remove(&f) { self.state.folds.insert(f); },
            Act::Open(l) => {
                if self.list.is_some() { return self.shut_list(); }
                let made = self.rows().find(|r| sub(row_id(&r.id), "list") == l).and_then(|r| {
                    let Control::Choice { options, chosen } = &r.control else { return None };
                    let (near, screen) = (self.host.on_screen(self.host.board.spot(l)?.at), win::screen(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })?);
                    Menu::open(env, What::Choices { row: r.id.clone(), options: options.clone(), chosen: chosen.clone() }, near, screen.work, self.host.board.scale).ok()
                });
                if made.is_some() { (self.list, self.state.list) = (made, l); }
            }
            // The app is told that keys are waited for, so that it leaves them to us meanwhile.
            Act::Keys(r) => { if self.state.keys.as_ref().is_some_and(|k| k.0 == r) { return self.no_keys(env); } env.tell(Did::Set { row: r.clone(), value: Value::Keys(String::new()) }); self.state.keys = Some((r, String::new())); }
            Act::Tell(d) => { self.guess(&d); env.tell(d); }
            Act::Minimize => { let _ = unsafe { ShowWindow(h, SW_MINIMIZE) }; }
            Act::Maximize => { let _ = unsafe { ShowWindow(h, if self.state.is_big { SW_RESTORE } else { SW_MAXIMIZE }) }; }
            Act::CloseWindow => self.close(env),
            Act::Copy(t) => { crate::capsule::copy(h, &t); }
            Act::Link(l) => env.tell(Did::Link(l)),
            _ => {}
        }
    }
    /// A switch turns when it is pressed, not when the app has said so. If it did not go, the app sends the row again.
    fn guess(&mut self, d: &Did) {
        if let (Did::Languages(on), Page::Setup(s)) = (d, &mut self.page) { for p in &mut s.languages { p.on = on.contains(&p.id); } }
        let Did::Set { row, value } = d else { return };
        for r in self.state.panes.iter_mut().flat_map(|p| &mut p.rows).filter(|r| r.id == *row) {
            match (&mut r.control, value) { (Control::Switch(v), Value::On(on)) => *v = *on, (Control::Many { options, .. }, Value::Ticked(all)) => for o in options { o.on = all.contains(&o.id); }, (Control::Keys(k), Value::Keys(n)) if !n.is_empty() => k.clone_from(n), _ => {} }
        }
    }
    /// The keys are left as they were.
    fn no_keys(&mut self, env: &Env) {
        let Some((r, _)) = self.state.keys.take() else { return };
        let old = self.rows().find(|x| x.id == r).and_then(|x| if let Control::Keys(k) = &x.control { Some(k.clone()) } else { None });
        if let Some(k) = old { env.tell(Did::Set { row: r, value: Value::Keys(k) }); }
        self.is_new = true;
    }
    pub fn close(&mut self, env: &Env) { if self.is_over { return; } self.is_over = true; self.shut_list(); self.no_keys(env); self.focus(env, 0); win::hide(self.host.hwnd); }
    pub fn end(&mut self) { self.shut_list(); self.host.board.texts.0.borrow_mut().clear(); self.host.end(); for i in self.icons { if !i.is_invalid() { let _ = unsafe { DestroyIcon(i) }; } } }

    pub fn letters(&mut self, env: &Env, e: &Ev) -> Option<isize> {
        let vk = VIRTUAL_KEY(e.wp as u16);
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (shift, ctrl) = (down(VK_SHIFT), down(VK_CONTROL));
        if self.state.keys.is_some() { return self.capture(env, e, vk, [ctrl, down(VK_MENU), shift, down(VK_LWIN) || down(VK_RWIN)]); }
        if let Some(l) = &mut self.list {
            if e.msg == WM_KEYDOWN { match l.key(vk, shift, env.look.is_rtl) { Some(None) => self.shut_list(), Some(Some(a)) => self.chose(env, a), None => {} } return Some(0); }
            if e.msg == WM_CHAR { if let Some(c) = char::from_u32(e.wp as u32) && !c.is_control() && c != ' ' { l.letter(c); } return Some(0); }
            return None;
        }
        let (field, focus) = (self.focused(), self.host.board.hands.focus);
        let is_combo = self.host.board.spot(focus).is_some_and(|s| s.say.role == Role::Combo);
        if e.msg == WM_SYSKEYDOWN && vk == VK_DOWN && is_combo { self.act(env, Act::Open(focus)); return Some(0); }
        if e.msg == WM_KEYDOWN {
            match vk {
                VK_ESCAPE => {
                    if field == Some(id(FIND)) || !self.state.find.is_empty() { self.set_text(id(FIND), ""); self.state.find.clear(); self.is_new = true; }
                    else if let Some(f) = field {
                        let old = self.rows().find(|r| field_id(&r.id) == f).and_then(|r| if let Control::Text { value, .. } = &r.control { Some(value.clone()) } else { None });
                        if let Some(o) = old { self.set_text(f, &o); }
                        self.focus(env, 0);
                    }
                    return Some(0);
                }
                VK_F if ctrl => { let i = id(FIND); if self.host.board.spot(i).is_some() { self.focus_on(env, i); if let Some(f) = self.host.board.texts.0.borrow().get(&i) { f.mark_all(); } } return Some(0); }
                VK_RETURN if field.is_some() => { if let Some(f) = field { self.written(env, f); } return Some(0); }
                // From what is looked for straight into what was found.
                VK_DOWN if field == Some(id(FIND)) => { let to = self.host.board.spots.iter().find(|s| s.act != Act::No && (s.scroll == id("content") || s.scroll == sub(id("languages"), "picks"))).map(|s| s.id); if let Some(i) = to { self.focus_on(env, i); } return Some(0); }
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_SPACE | VK_BACK | VK_DELETE | VK_PRIOR | VK_NEXT if field.is_some() => {}
                _ => if let Some(did) = self.host.board.key(vk, shift, env.look.is_rtl) {
                    let i = self.host.board.hands.focus;
                    if self.focused() != Some(i) { self.focus(env, i); }
                    if let Some((_, a)) = did { self.act(env, a); }
                    return Some(0);
                },
            }
        }
        if e.msg == WM_CHAR && (matches!(e.wp, 9 | 10 | 13 | 27) || field.is_none() && e.wp == 32) { return Some(0); }
        // Whoever begins to write without having gone anywhere is looking for something.
        if e.msg == WM_CHAR && field.is_none() && !ctrl && char::from_u32(e.wp as u32).is_some_and(|c| !c.is_control()) && self.host.board.spot(id(FIND)).is_some() { self.focus_on(env, id(FIND)); }
        if matches!(e.msg, WM_SYSKEYDOWN | WM_SYSKEYUP) { return None; }
        let to = self.focused()?;
        let r = { let mut t = self.host.board.texts.0.borrow_mut(); let f = t.get_mut(&to)?; f.touched(); f.send(e.msg, e.wp, e.lp) };
        self.typed();
        self.host.board.is_new = true;
        access::tell(self.host.hwnd, &self.host.board, self.host.board.scale);
        r
    }
    /// The keys they want: held ones are shown as they go down, and the first that is not only held ends it.
    fn capture(&mut self, env: &Env, e: &Ev, vk: VIRTUAL_KEY, held: [bool; 4]) -> Option<isize> {
        if !matches!(e.msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP) { return Some(0); }
        let mods: Vec<&str> = ["Ctrl", "Alt", "Shift", "Win"].into_iter().zip(held).filter(|m| m.1).map(|m| m.0).collect();
        let is_down = matches!(e.msg, WM_KEYDOWN | WM_SYSKEYDOWN);
        if is_down && vk == VK_ESCAPE && mods.is_empty() { self.no_keys(env); return Some(0); }
        let name = if is_down { key_name(vk) } else { None };
        let (row, shown) = self.state.keys.as_mut()?;
        *shown = mods.join("+");
        self.is_new = true;
        let Some(n) = name else { return Some(0) };
        let d = Did::Set { row: row.clone(), value: Value::Keys(mods.into_iter().chain([n.as_str()]).collect::<Vec<_>>().join("+")) };
        self.state.keys = None;
        self.guess(&d);
        env.tell(d);
        Some(0)
    }
    /// The words for what the pointer rests on, and where that is.
    pub fn tip(&self) -> Option<(String, Rect)> { if self.list.is_some() { return None; } self.host.board.tip().map(|s| (s.tip.clone(), self.host.on_screen(s.at))) }
}
/// English names, as they are kept in the settings. Those that are only held have none.
fn key_name(vk: VIRTUAL_KEY) -> Option<String> {
    let n = vk.0;
    let known = match vk {
        VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_LSHIFT | VK_RSHIFT | VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU | VK_CAPITAL | VK_NUMLOCK | VK_PROCESSKEY | VK_PACKET => return None,
        VK_SPACE => "Space", VK_TAB => "Tab", VK_RETURN => "Enter", VK_ESCAPE => "Esc", VK_BACK => "Backspace", VK_INSERT => "Insert", VK_DELETE => "Delete", VK_HOME => "Home", VK_END => "End", VK_PRIOR => "PageUp", VK_NEXT => "PageDown",
        VK_LEFT => "Left", VK_RIGHT => "Right", VK_UP => "Up", VK_DOWN => "Down", VK_PAUSE => "Pause", VK_SNAPSHOT => "PrintScreen", VK_SCROLL => "ScrollLock", VK_APPS => "Menu",
        _ if (0x70..=0x87).contains(&n) => return Some(format!("F{}", n - 0x6F)),
        _ if (0x60..=0x69).contains(&n) => return Some(format!("Num{}", n - 0x60)),
        _ => return Some(char::from_u32(unsafe { MapVirtualKeyW(n as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF).filter(|c| !c.is_control() && !c.is_whitespace())?.to_uppercase().collect()),
    };
    Some(known.into())
}
fn fields(n: &Node, out: &mut Vec<Id>) { if matches!(n.kind, Kind::Field) { out.push(n.id); } for k in &n.kids { fields(k, out); } }

#[cfg(test)]
mod tests {
    use super::*;
    /// Windows gives its menu for the window without drawing its own three buttons behind ours, and what cannot be done is grey.
    #[test]
    fn the_menu_of_the_window_is_there_and_the_old_buttons_are_not() {
        win::register();
        let bare = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 & !WS_SYSMENU.0);
        for (style, sizes) in [(bare, true), (WINDOW_STYLE(WS_CAPTION.0 | WS_MINIMIZEBOX.0), false)] {
            let h = win::make("a trial", WINDOW_EX_STYLE::default(), style, Rect::new(0, 0, 400, 300), None).unwrap();
            let m = win::system_menu(h);
            let can = |what: u32| unsafe { GetMenuState(m, what, MF_BYCOMMAND) } & MF_GRAYED.0 == 0;
            assert!(unsafe { GetMenuItemCount(Some(m)) } >= 6);
            assert_eq!([SC_RESTORE, SC_MOVE, SC_SIZE, SC_MINIMIZE, SC_MAXIMIZE, SC_CLOSE].map(can), [false, true, sizes, true, sizes, true]);
            assert_eq!(unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & WS_SYSMENU.0, 0);
            let _ = unsafe { DestroyWindow(h) };
        }
    }
    #[test]
    fn keys_have_the_names_they_are_kept_by() {
        for (k, n) in [(VK_SPACE, Some("Space")), (VK_F9, Some("F9")), (VK_CONTROL, None), (VK_A, Some("A")), (VK_NUMPAD7, Some("Num7")), (VK_NEXT, Some("PageDown"))] { assert_eq!(key_name(k).as_deref(), n); }
        // The names of Windows' own buttons are there on every computer.
        let n = names();
        eprintln!("{} | {} | {} | {}", n.least, n.most, n.back, n.close);
        assert!([&n.least, &n.most, &n.back, &n.close].iter().all(|t| !t.trim().is_empty() && t.chars().count() < 30));
    }
}
