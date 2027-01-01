//! The real keyboard and mouse: what is sent goes to whatever is in front, exactly as if a hand had done it.
use crate::guard::{Acting, Guard, MARK, is_hidden};
use crate::keys::{self, Chord, Mods};
use crate::{Button, Snag, Trouble, Way, win};
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::Ime::{IMC_SETCONVERSIONMODE, IMC_SETOPENSTATUS, ImmGetDefaultIMEWnd};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn taken_over() -> Trouble { trouble(Snag::TookOver, "the person took over the mouse or keyboard") }
pub fn no_turn() -> Trouble { trouble(Snag::Stuck, "another task is using the mouse and keyboard, so nothing was done: try again when it has ended") }
pub fn trouble(kind: Snag, why: impl Into<String>) -> Trouble { Trouble { kind, why: why.into() } }

/// All of it in one go: nothing the person or another program does comes in between.
pub fn send(all: &[INPUT]) -> Result<(), Trouble> {
    if all.is_empty() { return Ok(()); }
    if is_hidden() { return Err(trouble(Snag::OutOfReach, "this window is on a desktop without mouse and keyboard: use the control itself")); }
    let n = unsafe { SendInput(all, size_of::<INPUT>() as i32) } as usize;
    if n == all.len() { return Ok(()); }
    // Half a shortcut would leave a key down.
    let up: Vec<INPUT> = all.iter().take(n).filter_map(|i| if i.r#type == INPUT_KEYBOARD { let k = unsafe { i.Anonymous.ki }; (!k.dwFlags.contains(KEYEVENTF_KEYUP) && !k.dwFlags.contains(KEYEVENTF_UNICODE)).then(|| up_of(k.wVk.0)) } else { None }).collect();
    if !up.is_empty() { unsafe { SendInput(&up, size_of::<INPUT>() as i32) }; }
    Err(trouble(Snag::ShutOut, "Windows takes no input just now: the screen is locked, or it shows a question of its own that only the person can answer"))
}

// ---- keys

pub fn key(vk: u16, extended: bool, up: bool, layout: HKL) -> INPUT {
    // Print Screen and Pause have codes of their own that Windows does not give.
    let scan = match vk { 0x2C => 0x37, 0x13 => 0x45, _ => (unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(layout)) }) as u16 };
    let mut f = KEYBD_EVENT_FLAGS(0);
    if up { f |= KEYEVENTF_KEYUP; }
    if extended { f |= KEYEVENTF_EXTENDEDKEY; }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: f, time: 0, dwExtraInfo: MARK } } }
}
pub fn tap(vk: u16, extended: bool, layout: HKL) -> [INPUT; 2] { [key(vk, extended, false, layout), key(vk, extended, true, layout)] }
/// What lets go of a key or a mouse button.
pub fn up_of(vk: u16) -> INPUT {
    match VIRTUAL_KEY(vk) { VK_LBUTTON => mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0), VK_RBUTTON => mouse(MOUSEEVENTF_RIGHTUP, 0, 0, 0), VK_MBUTTON => mouse(MOUSEEVENTF_MIDDLEUP, 0, 0, 0), _ => key(vk, keys::is_extended(vk), true, unsafe { GetKeyboardLayout(0) }) }
}
fn letter(unit: u16, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, time: 0, dwExtraInfo: MARK } } }
}

/// The keyboard of whatever has the keyboard now. A program can have another one than ours.
pub fn layout() -> HKL {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let at = if unsafe { GetGUIThreadInfo(0, &mut g) }.is_ok() && !g.hwndFocus.is_invalid() { g.hwndFocus } else { unsafe { GetForegroundWindow() } };
    let of = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(at, None)) };
    if of.is_invalid() { unsafe { GetKeyboardLayout(0) } } else { of }
}

/// A Chinese, Japanese or Korean word that is only half written: what is written meanwhile would land inside of it. Closing the input method ends
/// it as it stands, where a key could press something. When this is let go of it is open again, as the person had it. Only for where keys go.
pub struct Word { of: HWND, ime: HWND, mode: isize }
/// So long its program may take for all of it, each time. It answers at once, or it is busy and nobody waits for it.
const WORD: Duration = Duration::from_millis(100);
fn ask_ime(ime: HWND, from: Instant, what: u32, to: isize) -> Option<isize> { win::ask_within(WORD.saturating_sub(from.elapsed()), ime, WM_IME_CONTROL, what as usize, to) }
// From imm.h, where `windows` has only the two that set.
const IMC_GETCONVERSIONMODE: u32 = 1;
const IMC_GETOPENSTATUS: u32 = 5;
impl Word {
    pub fn end(in_window: HWND, stop: &Stop) -> Option<Word> {
        let of = win::keyboard_in(in_window)?;
        if !keys::composes(unsafe { GetKeyboardLayout(win::thread(of).0) }) || stop.is_set() || win::is_hung(of) { return None; }
        let ime = win::some(unsafe { ImmGetDefaultIMEWnd(of) })?;
        let from = Instant::now();
        if ask_ime(ime, from, IMC_GETOPENSTATUS, 0)? == 0 { return None; }
        let mode = ask_ime(ime, from, IMC_GETCONVERSIONMODE, 0)?;
        // One that does not answer in time closes a moment later, and is to be open again as well.
        ask_ime(ime, from, IMC_SETOPENSTATUS, 0);
        Some(Word { of, ime, mode })
    }
}
impl Drop for Word { fn drop(&mut self) { if win::is_hung(self.of) { return; } let from = Instant::now(); for (what, to) in [(IMC_SETOPENSTATUS, 1), (IMC_SETCONVERSIONMODE, self.mode)] { ask_ime(self.ime, from, what, to); } } }

/// Everything that is sent for a chord: modifiers down, the key, modifiers up in the other order.
pub fn chord(c: &Chord, times: u32, layout: HKL) -> Result<Vec<INPUT>, String> {
    let (mods, k) = keys::resolve(c, layout)?;
    let held = mods.keys();
    let mut out: Vec<INPUT> = held.iter().map(|m| key(*m, keys::is_extended(*m), false, layout)).collect();
    if let Some((vk, ext)) = k { for _ in 0..times.max(1) { out.extend(tap(vk, ext, layout)); } }
    out.extend(held.iter().rev().map(|m| key(*m, keys::is_extended(*m), true, layout)));
    // Modifiers alone are one press each time: Win opens Start and closes it again.
    if k.is_none() { let once = out.clone(); for _ in 1..times.max(1) { out.extend_from_slice(&once); } }
    Ok(out)
}

/// The text as the keys of this keyboard, and what has none as a sign of its own. A line break is `line`, a tab is the Tab key.
/// `signs`: all of it as signs, for whoever does not go by the keyboard.
pub fn letters(text: &str, layout: HKL, caps: bool, line: &Chord, signs: bool) -> Vec<Vec<INPUT>> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => out.push(chord(line, 1, layout).unwrap_or_default()),
            '\t' => out.push(tap(VK_TAB.0, false, layout).to_vec()),
            c => out.push(match keys::on_keyboard(c, layout).filter(|(vk, m)| !signs && (m.is_none() || *m == Mods::SHIFT) && keys::writes(*vk, *m == Mods::SHIFT, c, layout)) {
                Some((vk, m)) => {
                    // Caps Lock turns Shift round for letters.
                    let shift = (m == Mods::SHIFT) != (caps && c.is_alphabetic() && c.to_lowercase().ne(c.to_uppercase()));
                    let t = tap(vk, false, layout);
                    if shift { vec![key(VK_LSHIFT.0, false, false, layout), t[0], t[1], key(VK_LSHIFT.0, false, true, layout)] } else { t.to_vec() }
                }
                None => { let mut b = [0u16; 2]; let u = c.encode_utf16(&mut b); u.iter().map(|u| letter(*u, false)).chain(u.iter().map(|u| letter(*u, true))).collect() }
            }),
        }
    }
    out
}

// ---- the mouse

fn mouse(f: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT { INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: f, time: 0, dwExtraInfo: MARK } } } }

/// All screens together, with the main one at 0, 0: others may lie at less than nothing.
#[derive(Debug, Clone, Copy)]
pub struct Screens { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
impl Screens {
    pub fn now() -> Screens { let m = |i| unsafe { GetSystemMetrics(i) }; Screens { x: m(SM_XVIRTUALSCREEN), y: m(SM_YVIRTUALSCREEN), w: m(SM_CXVIRTUALSCREEN).max(1), h: m(SM_CYVIRTUALSCREEN).max(1) } }
    /// Windows wants 65536 parts of it all. The middle of the pixel is meant, or the rounding makes it the one beside.
    fn part(p: i32, from: i32, size: i32) -> i32 { let p = (p - from).clamp(0, size - 1) as i64; ((p * 2 + 1) * 32768 / size as i64) as i32 }
    pub fn go(&self, x: i32, y: i32) -> INPUT { mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, Screens::part(x, self.x, self.w), Screens::part(y, self.y, self.h), 0) }
    pub fn has(&self, x: i32, y: i32) -> bool { x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h }
}
/// Which button of the mouse does what the person calls left: some have them the other way round, and SendInput means the ones on the mouse.
fn button(b: Button) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS, VIRTUAL_KEY) {
    let is_turned = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    match (b, is_turned) { (Button::Left, false) | (Button::Right, true) => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, VK_LBUTTON), (Button::Middle, _) => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, VK_MBUTTON), _ => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, VK_RBUTTON) }
}
pub fn pointer() -> Option<(i32, i32)> { let mut p = POINT::default(); unsafe { GetCursorPos(&mut p) }.is_ok().then_some((p.x, p.y)) }

// ---- in turn with the person

/// How text is given: so many signs in one call, and so long a breath after them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace { pub at_once: usize, pub breath_ms: u64, pub signs: bool }

/// The real mouse and keyboard while we have them. What is held is let go of when this goes, however it ends.
pub struct Real<'a> { guard: &'a Guard, stop: &'a Stop, act: Acting, held: Vec<u16> }
impl Drop for Real<'_> { fn drop(&mut self) { self.let_go(); } }
impl<'a> Real<'a> {
    pub fn take(guard: &'a Guard, stop: &'a Stop) -> Result<Real<'a>, Trouble> {
        if stop.is_set() { return Err(trouble(Snag::Stopped, "stopped before it was done")); }
        if is_hidden() { return Err(trouble(Snag::OutOfReach, "this window is on a desktop without mouse and keyboard: only what a control can be told works there")); }
        let r = Real { guard, stop, act: guard.acting(stop.clone()), held: Vec::new() };
        r.go_on()?;
        if !r.act.is_guarded() { return Err(no_turn()); }
        r.free_hands()?;
        Ok(r)
    }
    /// Our letters would be commands while the person holds Ctrl. They mostly let go at once.
    fn free_hands(&self) -> Result<(), Trouble> {
        self.go_on()?;
        if !self.guard.modifiers_held() { return Ok(()); }
        match self.stop.until(Duration::from_millis(1500), || (!self.guard.modifiers_held()).then_some(())) { Some(()) => Ok(()), None => { self.go_on()?; Err(trouble(Snag::TookOver, "the person is holding Ctrl, Shift, Alt or the Windows key, so nothing was pressed")) } }
    }
    pub fn go_on(&self) -> Result<(), Trouble> {
        if self.act.taken() { return Err(taken_over()); }
        if self.stop.is_set() { return Err(trouble(Snag::Stopped, "stopped")); }
        Ok(())
    }
    pub fn rest(&self, ms: u64) -> Result<(), Trouble> { self.stop.rest(Duration::from_millis(ms)); self.go_on() }
    pub fn send(&self, all: &[INPUT]) -> Result<(), Trouble> { self.go_on()?; let r = send(all); self.guard.sent(); r }
    /// Down until it is let go of.
    fn hold(&mut self, vk: u16, how: INPUT) -> Result<(), Trouble> { self.guard.hold(vk, true); self.held.push(vk); self.send(&[how]) }
    pub fn let_go(&mut self) {
        let up: Vec<INPUT> = self.held.iter().rev().map(|k| up_of(*k)).collect();
        if !up.is_empty() { let _ = send(&up); self.guard.sent(); }
        for k in std::mem::take(&mut self.held) { self.guard.hold(k, false); }
    }

    pub fn chord(&self, c: &Chord, times: u32) -> Result<(), Trouble> {
        let all = chord(c, times, layout()).map_err(|e| trouble(Snag::WrongUse, e))?;
        // Many in one go cannot be stopped. A hand's breadth at a time can.
        for part in all.chunks(if times > 20 && c.mods.is_none() { 40 } else { usize::MAX }) { self.send(part)?; if times > 20 { self.rest(1)?; } }
        Ok(())
    }
    /// So many signs in one call, and then a breath: the person can stop it in between, and no program has to take in more than it can.
    pub fn write(&self, text: &str, line: &Chord, pace: Pace) -> Result<usize, Trouble> {
        let caps = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 == 1;
        let l = layout();
        let all = letters(text, l, caps, line, pace.signs || keys::composes(l));
        let mut done = 0;
        for part in all.chunks(pace.at_once.max(1)) {
            if done > 0 { self.rest(pace.breath_ms)?; }
            self.send(&part.concat())?;
            done += part.len();
        }
        Ok(done)
    }

    pub fn move_to(&self, x: i32, y: i32) -> Result<(), Trouble> {
        let s = Screens::now();
        if !s.has(x, y) { return Err(trouble(Snag::OutOfReach, format!("({x}, {y}) is outside of the screens"))); }
        self.send(&[s.go(x, y)])
    }
    pub fn click(&self, x: i32, y: i32, b: Button, times: u8, with: Mods, hold_ms: u32) -> Result<(), Trouble> {
        let s = Screens::now();
        if !s.has(x, y) { return Err(trouble(Snag::OutOfReach, format!("({x}, {y}) is outside of the screens"))); }
        let (l, (down, up, vk)) = (layout(), button(b));
        let held = with.keys();
        let mut all = vec![s.go(x, y)];
        all.extend(held.iter().map(|k| key(*k, keys::is_extended(*k), false, l)));
        for k in &held { self.guard.hold(*k, true); }
        let after: Vec<INPUT> = held.iter().rev().map(|k| key(*k, keys::is_extended(*k), true, l)).collect();
        let r = if hold_ms > 0 {
            all.push(mouse(down, 0, 0, 0));
            self.guard.hold(vk.0, true);
            let r = self.send(&all).and_then(|()| self.rest(hold_ms as u64));
            let _ = send(&[vec![mouse(up, 0, 0, 0)], after].concat());
            self.guard.hold(vk.0, false);
            r
        } else {
            for _ in 0..times.max(1) { all.push(mouse(down, 0, 0, 0)); all.push(mouse(up, 0, 0, 0)); }
            all.extend(after);
            self.send(&all)
        };
        for k in &held { self.guard.hold(*k, false); }
        self.guard.sent();
        r
    }
    pub fn button_down(&mut self, b: Button) -> Result<(), Trouble> { let (down, _, vk) = button(b); self.hold(vk.0, mouse(down, 0, 0, 0)) }
    pub fn wheel(&self, way: Way, notches: f64) -> Result<(), Trouble> {
        let n = (notches * WHEEL_DELTA as f64).round().clamp(-120_000.0, 120_000.0) as i32;
        let (f, n) = match way { Way::Up | Way::Start => (MOUSEEVENTF_WHEEL, n), Way::Down | Way::End => (MOUSEEVENTF_WHEEL, -n), Way::Right => (MOUSEEVENTF_HWHEEL, n), Way::Left => (MOUSEEVENTF_HWHEEL, -n) };
        // One notch at a time: many programs count events and not how far.
        let mut left = n;
        let mut all = Vec::new();
        while left != 0 { let step = left.clamp(-(WHEEL_DELTA as i32), WHEEL_DELTA as i32); all.push(mouse(f, 0, 0, step)); left -= step; }
        for part in all.chunks(5) { self.send(part)?; if all.len() > 5 { self.rest(4)?; } }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What Windows makes of the parts: the pixel it lands on.
    fn lands(part: i32, from: i32, size: i32) -> i32 { from + (part as i64 * size as i64 / 65536) as i32 }
    #[test]
    fn every_pixel_of_several_screens() {
        for (from, size) in [(0, 1920), (-1920, 4480), (-2560, 6400), (0, 1), (-7, 1281), (0, 7680)] { for p in from..from + size { assert_eq!(lands(Screens::part(p, from, size), from, size), p, "{p} in {from}+{size}"); } }
        let s = Screens { x: -1920, y: 0, w: 3840, h: 1200 };
        assert!(s.has(-1920, 0) && !s.has(1920, 0) && !s.has(-1921, 5));
    }
    #[test]
    fn a_chord_lets_go_of_everything() {
        let l = unsafe { GetKeyboardLayout(0) };
        let all = chord(&keys::parse("ctrl+shift+left").unwrap()[0], 3, l).unwrap();
        let told: Vec<(u16, bool, bool)> = all.iter().map(|i| { let k = unsafe { i.Anonymous.ki }; assert_eq!(k.dwExtraInfo, MARK); (k.wVk.0, k.dwFlags.contains(KEYEVENTF_KEYUP), k.dwFlags.contains(KEYEVENTF_EXTENDEDKEY)) }).collect();
        assert_eq!(told[..2], [(0xA2, false, false), (0xA0, false, false)]);
        assert_eq!(told[2..4], [(0x25, false, true), (0x25, true, true)]);
        assert_eq!((told.len(), &told[8..]), (10, &[(0xA0, true, false), (0xA2, true, false)][..]));
        assert_eq!(chord(&keys::parse("win").unwrap()[0], 2, l).unwrap().len(), 4);
    }
    /// Its program is busy with something else and answers nobody.
    #[test]
    fn a_half_written_word_does_not_hold_anybody_up() {
        let (tell, hear) = std::sync::mpsc::channel();
        let busy = std::thread::spawn(move || {
            let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }.unwrap();
            tell.send(win::id_of(h)).unwrap();
            std::thread::sleep(Duration::from_secs(2));
            let _ = unsafe { DestroyWindow(h) };
        });
        let h = win::hwnd(hear.recv().unwrap());
        let t = Instant::now();
        drop(Word { of: h, ime: h, mode: 0 });
        assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
        busy.join().unwrap();
    }
    #[test]
    fn letters_go_as_keys_or_as_signs() {
        let l = unsafe { GetKeyboardLayout(0) };
        let enter = keys::parse("shift+enter").unwrap()[0];
        let all = letters("aB\r\n\t😀", l, false, &enter, false);
        let vk = |i: &INPUT| unsafe { i.Anonymous.ki }.wVk.0;
        assert_eq!(all.len(), 5);
        assert_eq!((all[0].len(), vk(&all[0][0]), all[1].len(), vk(&all[1][0]), vk(&all[1][1])), (2, 0x41, 4, 0xA0, 0x42));
        assert_eq!((all[2].len(), vk(&all[2][1]), vk(&all[3][0])), (4, 0x0D, 0x09));
        // A sign of two halves goes down whole before it comes up.
        let e: Vec<(u16, bool)> = all[4].iter().map(|i| { let k = unsafe { i.Anonymous.ki }; (k.wScan, k.dwFlags.contains(KEYEVENTF_KEYUP)) }).collect();
        assert_eq!(e, [(0xD83D, false), (0xDE00, false), (0xD83D, true), (0xDE00, true)]);
        assert_eq!((letters("a", l, true, &enter, false)[0].len(), letters("A", l, true, &enter, false)[0].len(), letters("1", l, true, &enter, false)[0].len()), (4, 2, 2), "Caps Lock");
    }
}
