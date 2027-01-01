//! Words out of a picture, by the text recognition that is in Windows: for programs that draw everything themselves and tell nobody of it.
use crate::ask::lock;
use crate::canvas::Canvas;
use crate::{Blind, Can, Control, Eyes, Format, Kind, Picture, Rect, State, WinId, tree, win};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wf_base::stop::Stop;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::Result;

/// What [`Control::made_by`] says of something that was only read in a picture.
pub(crate) const PICTURE: &str = "Picture";
/// So long may one picture take to be read.
const READ: Duration = Duration::from_secs(5);

/// Words that belong together, and where in the picture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece { pub text: String, pub at: Rect }

/// One for the languages the person reads in, or else for any that is there.
fn engine() -> Result<OcrEngine> { OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?)) }

/// Without colours, and so many times as large with soft edges. Of a thousand small letters 32 were wrong as they are, 6 at twice the size and 7 at
/// three times. In a menu bar, where each word stands alone, one in ten was not seen at all at twice the size, and all were at three times.
fn enlarged(c: &Canvas, times: u32) -> Result<Vec<u8>> {
    let grey: Vec<u8> = c.data.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
    if times <= 1 { return Ok(grey); }
    let (w, h) = (c.w * times, c.h * times);
    let mut out = vec![0u8; w as usize * h as usize];
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&wic.CreateBitmapFromMemory(c.w, c.h, &GUID_WICPixelFormat8bppGray, c.w, &grey)?, w, h, WICBitmapInterpolationModeHighQualityCubic)?;
        scaler.CopyPixels(std::ptr::null(), w, &mut out)?;
    }
    Ok(out)
}
/// The words in a part of it, line by line.
fn lines(w: u32, grey: &[u8]) -> Result<Vec<Vec<Piece>>> {
    let to = DataWriter::new()?;
    to.WriteBytes(grey)?;
    let picture = SoftwareBitmap::CreateCopyFromBuffer(&to.DetachBuffer()?, BitmapPixelFormat::Gray8, w as i32, (grey.len() / w.max(1) as usize) as i32)?;
    let got = engine()?.RecognizeAsync(&picture)?.join()?;
    let mut out = Vec::new();
    // It sometimes takes a straight picture for one that hangs askew, turns it round its middle, and says where things are then. They are turned back.
    let turned = got.TextAngle().and_then(|a| a.Value()).unwrap_or(0.0).to_radians();
    let (sin, cos) = turned.sin_cos();
    let middle = (w as f64 / 2.0, (grey.len() / w.max(1) as usize) as f64 / 2.0);
    for line in got.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            let (x, y) = (r.X as f64 + r.Width as f64 / 2.0 - middle.0, r.Y as f64 + r.Height as f64 / 2.0 - middle.1);
            let (x, y) = (middle.0 + x * cos - y * sin, middle.1 + x * sin + y * cos);
            words.push(Piece { text: word.Text()?.to_string_lossy(), at: Rect::new((x - r.Width as f64 / 2.0) as i32, (y - r.Height as f64 / 2.0) as i32, r.Width.ceil() as i32, r.Height.ceil() as i32) });
        }
        out.push(words);
    }
    Ok(out)
}
/// Words with much room between them are not one thing: the names in a menu bar, the columns of a table.
fn split(words: Vec<Piece>) -> Vec<Piece> {
    let high = words.iter().map(|w| w.at.h).max().unwrap_or(0);
    let mut out: Vec<Piece> = Vec::new();
    for w in words {
        match out.last_mut() {
            Some(l) if w.at.x - l.at.right() <= high.max(6) => { l.text.push(' '); l.text.push_str(&w.text); l.at = crate::picture::around(l.at, w.at); }
            _ => out.push(w),
        }
    }
    out
}
/// Row by row from the top, and in each from the left.
fn in_order(mut all: Vec<Piece>) -> Vec<Piece> {
    all.sort_by_key(|p| p.at.y + p.at.h / 2);
    let mut rows: Vec<(i32, Vec<Piece>)> = Vec::new();
    for p in all { let y = p.at.y + p.at.h / 2; match rows.last_mut() { Some((at, row)) if y - *at < (p.at.h / 2).max(3) => row.push(p), _ => rows.push((y, vec![p])) } }
    rows.into_iter().flat_map(|(_, mut r)| { r.sort_by_key(|p| p.at.x); r }).collect()
}
/// Without the dot before a line in a list, and what the frame round a button looks like: "Save\".
fn bare(s: &str) -> String {
    let s = wf_base::text::clean(s, false);
    let t = s.trim_matches(['\u{2022}', '\u{b7}', '|', ' ']);
    t.strip_suffix('\\').filter(|r| !r.contains(['\\', ':'])).unwrap_or(t).trim_end().to_string()
}
/// All there is to read in it. `scale` is how many of its points a point of a screen that is not enlarged has become: that says how small the letters are.
pub(crate) fn find(c: &Canvas, scale: f64) -> Result<Vec<Piece>> {
    // The whole of a large screen, 22,000 letters: 106 of them wrong after 0.44 s as it is, one after 0.66 s at twice the size, none after 1.3 s at three times.
    let points = |t: u32| c.w as u64 * c.h as u64 * (t * t) as u64;
    find_at(c, if scale < 1.3 && points(3) <= 10_000_000 { 3 } else if scale < 1.8 && points(2) <= 60_000_000 { 2 } else { 1 })
}
/// In tiles at the same time, none of them larger than Windows takes, which overlap by a line and a long word. Each keeps what has its middle in what
/// is its own.
fn find_at(c: &Canvas, times: u32) -> Result<Vec<Piece>> {
    if c.w < 8 || c.h < 8 { return Ok(Vec::new()); }
    let largest = OcrEngine::MaxImageDimension().unwrap_or(2600).max(1000);
    let grey = enlarged(c, times)?;
    let (w, h) = (c.w * times, c.h * times);
    let (high, wide) = (30 * times, (160 * times).min(largest / 4));
    let rows = (c.h / 200).clamp(1, 6).max(if h <= largest { 1 } else { h.div_ceil(largest - 2 * high) });
    let columns = if w <= largest { 1 } else { w.div_ceil(largest - 2 * wide) };
    let (own_w, own_h) = (w.div_ceil(columns), h.div_ceil(rows));
    let read = |tile: u32| -> Result<Vec<Piece>> {
        let (row, column) = (tile / columns, tile % columns);
        let (left, right) = ((column * own_w).saturating_sub(wide), ((column + 1) * own_w + wide).min(w));
        let (top, bottom) = ((row * own_h).saturating_sub(high), ((row + 1) * own_h + high).min(h));
        if left >= right || top >= bottom { return Ok(Vec::new()); }
        let part: Vec<u8> = if columns == 1 { grey.get(top as usize * w as usize..bottom as usize * w as usize).unwrap_or(&[]).to_vec() } else { (top..bottom).flat_map(|y| grey.get(y as usize * w as usize + left as usize..y as usize * w as usize + right as usize).unwrap_or(&[]).iter().copied()).collect() };
        let got = lines(right - left, &part)?.into_iter().flat_map(|l| if columns == 1 { split(l) } else { l });
        // A line that goes on in the next tile is put together from its words. One right at the edge may be seen a little elsewhere from there.
        let near = if columns == 1 { 0 } else { 4 * times as i32 };
        let is_own = |at: i32, own: u32, i: u32, of: u32| (at + near).div_euclid(own as i32).min(of as i32 - 1) >= i as i32 && (at - near).div_euclid(own as i32).min(of as i32 - 1) <= i as i32;
        Ok(got.map(|mut p| { p.at.x += left as i32; p.at.y += top as i32; p }).filter(|p| is_own(p.at.y + p.at.h / 2, own_h, row, rows) && is_own(p.at.x + p.at.w / 2, own_w, column, columns)).collect())
    };
    let next = std::sync::atomic::AtomicU32::new(0);
    let work = || { let mut out = Vec::new(); loop { let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if t >= rows * columns { return Ok(out); } out.append(&mut read(t)?); } };
    let all: Vec<Result<Vec<Piece>>> = std::thread::scope(|s| { let others: Vec<_> = (1..(rows * columns).min(6)).filter_map(|_| std::thread::Builder::new().spawn_scoped(s, work).ok()).collect(); let first = work(); std::iter::once(first).chain(others.into_iter().map(|t| t.join().unwrap_or_else(|_| Ok(Vec::new())))).collect() });
    let mut out = Vec::new();
    for a in all { out.append(&mut a?); }
    if columns > 1 { out = put_together(out); }
    let t = times as i32;
    Ok(in_order(out.into_iter().map(|p| Piece { text: bare(&p.text), at: Rect::new(p.at.x / t, p.at.y / t, p.at.w.div_euclid(t) + 1, p.at.h.div_euclid(t) + 1) }).filter(|p| tree::says_something(&p.text)).collect()))
}
/// Words from several tiles, some of them met twice: each once, and those of one line and close together as one.
fn put_together(mut words: Vec<Piece>) -> Vec<Piece> {
    words.sort_by_key(|p| p.at.y + p.at.h / 2);
    let mut rows: Vec<Vec<Piece>> = Vec::new();
    for p in words {
        // Rows may stand beside each other at slightly different heights: the last few are looked at, and the nearest one is it.
        let middle = p.at.y + p.at.h / 2;
        let at = rows.iter().enumerate().rev().take(8).filter_map(|(i, r)| r.last().map(|l| (i, (l.at.y + l.at.h / 2 - middle).abs(), l.at.h))).filter(|(_, far, h)| *far * 3 < (*h).min(p.at.h).max(6)).min_by_key(|r| r.1).map(|r| r.0);
        match at.and_then(|i| rows.get_mut(i)) { Some(r) => r.push(p), None => rows.push(vec![p]) }
    }
    rows.into_iter().flat_map(|mut r| {
        r.sort_by_key(|p| p.at.x);
        let mut once: Vec<Piece> = Vec::with_capacity(r.len());
        for p in r {
            match once.last_mut() {
                Some(l) if l.at.right().min(p.at.right()) - l.at.x.max(p.at.x) > l.at.w.min(p.at.w) / 2 => if p.at.w > l.at.w { *l = p; },
                _ => once.push(p),
            }
        }
        split(once)
    }).collect()
}
/// How much larger than usual everything is drawn on the screen there.
fn enlargement(x: i32, y: i32) -> f64 { let (mut dx, mut dy) = (96, 96); let _ = unsafe { GetDpiForMonitor(MonitorFromPoint(windows::Win32::Foundation::POINT { x, y }, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dx, &mut dy) }; dx as f64 / 96.0 }
/// `size` is that of the picture, `place` what it shows of the screen.
fn controls(pieces: Vec<Piece>, size: (u32, u32), place: Rect, window: impl Fn(i32, i32) -> WinId) -> Vec<Control> {
    let (fx, fy) = (place.w as f64 / size.0.max(1) as f64, place.h as f64 / size.1.max(1) as f64);
    let (made_by, none): (Arc<str>, Arc<str>) = (PICTURE.into(), "".into());
    pieces.into_iter().map(|p| {
        let rect = Rect::new(place.x + (p.at.x as f64 * fx) as i32, place.y + (p.at.y as f64 * fy) as i32, (p.at.w as f64 * fx).ceil() as i32, (p.at.h as f64 * fy).ceil() as i32);
        let (x, y) = rect.middle();
        Control { n: 0, kind: Kind::Text, name: wf_base::text::cut(&p.text, 600), value: None, hint: None, state: State::default(), can: Can::default(), rect, window: window(x, y), depth: 0, parent: None, made_by: made_by.clone(), class: none.clone(), auto_id: none.clone(), count: None, range: None, element: None }
    }).collect()
}
/// Whether a window tells of nothing in it but, at most, its menus.
pub(crate) fn is_silent(cs: &[Control], window: WinId) -> bool { !cs.iter().any(|c| c.window == window && !c.state.is_out_of_sight && !matches!(c.kind, Kind::Menu | Kind::MenuItem | Kind::Group | Kind::Bar | Kind::Pane)) }

impl Eyes {
    /// Words in the picture with their places, by Windows' own text recognition: for programs that tell of no controls. Each has a number, is made
    /// by "Picture" and can only be clicked. Letters can be wrong, 0 and O most of all.
    pub fn words_in(&self, p: &Picture, stop: &Stop) -> Vec<Control> {
        let _p = win::Pixels::real();
        let canvas = match p.format { Format::Raw => Canvas { w: p.w, h: p.h, data: p.bytes.clone() }, _ => match Canvas::unpacked(&p.bytes) { Ok(c) => c, Err(_) => return Vec::new() } };
        if canvas.data.len() != canvas.w as usize * canvas.h as usize * 4 { return Vec::new(); }
        // The picture does not say of which window it is. One that lies in just that place, or else whichever is on top at each word.
        let seen: Vec<(WinId, Rect)> = self.desk(|d| win::all().into_iter().filter(|h| win::is_visible(*h) && !win::is_cloaked(*h) && !d.is_own(*h)).map(|h| (win::id_of(h), win::rect(h))).filter(|w| !w.1.both(&p.of).is_empty()).collect());
        let same = seen.iter().find(|w| w.1 == p.of).map(|w| w.0);
        self.read_words(canvas, p.of, move |x, y| same.or_else(|| seen.iter().find(|w| w.1.has(x, y)).map(|w| w.0)).unwrap_or(0), READ, stop)
    }
    fn read_words(&self, canvas: Canvas, place: Rect, window: impl Fn(i32, i32) -> WinId, most: Duration, stop: &Stop) -> Vec<Control> {
        let size = (canvas.w, canvas.h);
        let scale = enlargement(place.middle().0, place.middle().1) * size.0 as f64 / place.w.max(1) as f64;
        let Ok(Ok(found)) = self.inner.askers.ask(0, most, stop, move |_| find(&canvas, scale)) else { return Vec::new() };
        let mut out = controls(found, size, place, window);
        lock(&self.inner.numbers).get_or_insert_with(tree::Numbers::new).give(&mut out, &[]);
        out
    }
    /// All that can be read in it, without its title and the three signs beside that.
    pub(crate) fn words_in_window(&self, w: &crate::Window, black: &[Rect], most: Duration, stop: &Stop) -> std::result::Result<Vec<Control>, Blind> {
        let (x, y) = w.rect.middle();
        let top = w.rect.y + (enlargement(x, y) * 34.0) as i32;
        let mut all = self.words_of(w.id, None, black, most, stop)?;
        all.retain(|m| m.rect.bottom() >= top || !w.title.contains(&m.name) && m.name.chars().count() > 2);
        Ok(all)
    }
    /// What can be read in a window that is allowed to be looked at. What lies on these places is black before.
    pub(crate) fn words_of(&self, window: WinId, part: Option<Rect>, black: &[Rect], most: Duration, stop: &Stop) -> std::result::Result<Vec<Control>, Blind> {
        let from = Instant::now();
        let place = win::rect(win::hwnd(window));
        let mut canvas = self.of_window(window, self.is_on_screen(), stop)?;
        let (fx, fy) = (canvas.w as f64 / place.w.max(1) as f64, canvas.h as f64 / place.h.max(1) as f64);
        let there = |r: &Rect| Rect::new(((r.x - place.x) as f64 * fx) as i32, ((r.y - place.y) as f64 * fy) as i32, (r.w as f64 * fx).ceil() as i32, (r.h as f64 * fy).ceil() as i32);
        for r in black { canvas.black(there(r)); }
        let part = part.map_or(place, |p| p.both(&place));
        if part.is_empty() { return Ok(Vec::new()); }
        if part != place { canvas = canvas.cut(there(&part)); }
        Ok(self.read_words(canvas, part, |_, _| window, most.saturating_sub(from.elapsed()), stop))
    }
    /// The same words where they were, a little further on, or not any more.
    pub(crate) fn words_again(&self, c: &Control) -> Option<Control> {
        let r = c.rect;
        let near = Rect::new(r.x - 40, r.y - 30, r.w + 80, r.h + 60);
        let same = |o: &Control| wf_base::text::plain_name(&o.name) == wf_base::text::plain_name(&c.name);
        let far = |o: &Control| (o.rect.x - r.x).abs() + (o.rect.y - r.y).abs();
        let mut new = self.words_of(c.window, Some(near), &[], Duration::from_millis(900), &Stop::new()).ok()?.into_iter().filter(same).min_by_key(far)?;
        new.n = c.n;
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::drawn;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::*;
    /// Written as a program would, without a window.
    fn written(w: i32, h: i32, size: i32, dark: bool, texts: &[(i32, i32, &str)]) -> Canvas {
        drawn(w as u32, h as u32, |dc, _| unsafe {
            let font = CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, windows::core::w!("Segoe UI"));
            let (old, light, black) = (SelectObject(dc, font.into()), COLORREF(0xF3F3F3), COLORREF(0x202020));
            let (ink, paper) = if dark { (light, black) } else { (black, light) };
            SetTextColor(dc, ink); SetBkColor(dc, paper);
            let ground = CreateSolidBrush(paper);
            FillRect(dc, &RECT { left: 0, top: 0, right: w, bottom: h }, ground);
            for (x, y, t) in texts { let mut t: Vec<u16> = t.encode_utf16().collect(); DrawTextW(dc, &mut t, &mut RECT { left: *x, top: *y, right: w - 10, bottom: h }, DT_WORDBREAK | DT_NOPREFIX); }
            SelectObject(dc, old);
            let _ = DeleteObject(font.into()); let _ = DeleteObject(ground.into());
            true
        }).unwrap()
    }
    const DIALOG: &[(i32, i32, &str)] = &[(20, 10, "File"), (62, 10, "Edit"), (104, 10, "View"), (160, 10, "Window"), (20, 60, "Save changes to the document before closing?"), (20, 90, "Your changes will be lost if you do not save them."), (150, 150, "Save"), (240, 150, "Discard"), (340, 150, "Cancel")];

    #[test]
    fn what_a_drawn_window_says_and_where() {
        let _ = windows::core::init_mta();
        if engine().is_err() { return; }
        for (size, dark) in [(12, false), (12, true), (15, false)] {
            let p = find(&written(460, 190, size, dark, DIALOG), size as f64 / 12.0).unwrap();
            // Whether a w is a large one cannot be seen from the w.
            assert_eq!(p.iter().map(|p| p.text.to_lowercase()).collect::<Vec<_>>(), DIALOG.iter().map(|d| d.2.to_lowercase()).collect::<Vec<_>>(), "{size} {dark}");
            for (p, d) in p.iter().zip(DIALOG) { assert!((p.at.x - d.0).abs() <= 3 && (p.at.y - d.1 - size / 3).abs() <= 5, "{p:?} {d:?}"); }
        }
    }
    #[test]
    fn frames_and_dots_are_no_letters() {
        for (s, want) in [("\u{2022} Line 3", "Line 3"), ("Save\\", "Save"), ("C:\\", "C:\\"), ("| Name |", "Name"), ("a\\b\\", "a\\b\\")] { assert_eq!(bare(s), want); }
    }
    #[test]
    fn a_tall_window_is_read_in_parts_and_no_line_is_lost_or_told_twice() {
        let _ = windows::core::init_mta();
        if engine().is_err() { return; }
        let all: Vec<String> = (0..60).map(|i| format!("Delivery number {} to the north harbour", 100 + i * 7)).collect();
        let texts: Vec<(i32, i32, &str)> = all.iter().enumerate().map(|(i, t)| (20 + i as i32 % 3 * 30, 5 + i as i32 * 19, t.as_str())).collect();
        let t = Instant::now();
        let p = find(&written(900, 1160, 12, false, &texts), 1.0).unwrap();
        println!("a tall window: {:?}", t.elapsed());
        assert_eq!(p.len(), 60, "{p:?}");
        assert!(p.iter().zip(&texts).all(|(p, t)| (p.at.x - t.0).abs() <= 3 && (p.at.y - t.1).abs() <= 5), "{p:?}");
        assert!(p.iter().zip(&all).all(|(p, a)| wf_base::text::distance(&p.text, a) <= 1), "{p:?}");
    }
    /// As large as a whole screen of the kind people have at home: more than Windows reads at once.
    #[test]
    fn the_largest_screens_are_read_too_and_no_line_is_lost_or_told_twice() {
        let _ = windows::core::init_mta();
        if engine().is_err() { return; }
        for (w, h, size, scale, across, down) in [(3840, 2160, 12, 1.0, 9, 60), (3840, 2160, 24, 2.0, 5, 40), (1920, 1080, 12, 1.0, 4, 40), (5120, 1440, 12, 1.0, 11, 40)] {
            let all: Vec<String> = (0..across * down).map(|i| format!("Delivery number {} to the north harbour", 100 + i * 7)).collect();
            let texts: Vec<(i32, i32, &str)> = all.iter().enumerate().map(|(i, t)| (20 + i as i32 % across * (w / across) + i as i32 / across % 4 * 17, 5 + i as i32 / across * (h / down), t.as_str())).collect();
            let c = written(w, h, size, false, &texts);
            for times in std::env::var("WF_TIMES").ok().map_or(vec![0], |v| v.split(' ').filter_map(|t| t.parse().ok()).collect()) {
                let t = Instant::now();
                let p = if times == 0 { find(&c, scale) } else { find_at(&c, times) }.unwrap();
                let took = t.elapsed();
                let there = |i: usize| p.iter().filter(|p| texts.get(i).is_some_and(|t| (p.at.x - t.0).abs() <= size / 3 && (p.at.y - t.1).abs() <= size / 2 + 2)).collect::<Vec<_>>();
                let wrong: Vec<(&String, Vec<&Piece>)> = all.iter().enumerate().map(|(i, a)| (a, there(i))).filter(|(a, p)| p.len() != 1 || wf_base::text::distance(&p[0].text, a) > 1).collect();
                let letters: usize = all.iter().enumerate().map(|(i, a)| there(i).first().map_or(a.len(), |p| wf_base::text::distance(&p.text, a))).sum();
                println!("{w}x{h} at {scale}, times {times}: {took:?}, {} of {} pieces, {letters} of {} letters wrong, lines not as they are: {}", p.len(), all.len(), all.iter().map(String::len).sum::<usize>(), wrong.len());
                if std::env::var_os("WF_TIMES").is_none() { assert!(p.len() == all.len() && wrong.is_empty(), "{:?}", &wrong[..wrong.len().min(6)]); }
            }
        }
    }
    #[test]
    fn words_keep_their_numbers_and_places() {
        let pieces = vec![Piece { text: "OK".into(), at: Rect::new(10, 20, 30, 10) }, Piece { text: "OK".into(), at: Rect::new(60, 20, 30, 10) }];
        let mut n = tree::Numbers::new();
        let mut a = controls(pieces.clone(), (100, 50), Rect::new(-200, 100, 200, 100), |_, _| 5);
        n.give(&mut a, &[]);
        let mut b = controls(pieces, (100, 50), Rect::new(-190, 100, 200, 100), |_, _| 5);
        n.give(&mut b, &[]);
        assert_eq!((a[0].rect, a[0].window), (Rect::new(-180, 140, 60, 20), 5));
        assert!(a[0].n > 0 && a[0].n != a[1].n && a[0].n == b[0].n && a[1].n == b[1].n, "also when the window was moved");
        assert!(is_silent(&a[..0], 5) && !is_silent(&a, 5));
    }
}
