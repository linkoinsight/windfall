//! Pixels and what is done with them: cut, made smaller, blacked out, numbered, and packed.
use crate::Rect;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, IPropertyBag2, PROPBAG2, PROPVARIANT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STREAM_SEEK_SET};
use windows::Win32::System::Variant::{VARIANT, VT_R4};
use windows::core::{PWSTR, Result, w};

/// Blue, green, red and one unused for each point, the topmost row first.
#[derive(Clone)]
pub(crate) struct Canvas { pub w: u32, pub h: u32, pub data: Vec<u8> }
impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas { Canvas { w, h, data: vec![0; w as usize * h as usize * 4] } }
    fn row(&self, y: u32) -> &[u8] { let n = self.w as usize * 4; self.data.get(y as usize * n..(y as usize + 1) * n).unwrap_or(&[]) }
    fn inside(&self, r: Rect) -> Rect { r.both(&Rect::new(0, 0, self.w as i32, self.h as i32)) }
    pub fn black(&mut self, r: Rect) {
        let (r, n) = (self.inside(r), self.w as usize * 4);
        for y in r.y..r.bottom() { let at = y as usize * n; if let Some(p) = self.data.get_mut(at + r.x as usize * 4..at + r.right() as usize * 4) { p.fill(0); } }
    }
    pub fn cut(self, r: Rect) -> Canvas {
        let r = self.inside(r);
        if r.w as u32 == self.w && r.h as u32 == self.h { return self; }
        let mut data = Vec::with_capacity(r.w as usize * r.h as usize * 4);
        for y in r.y..r.bottom() { data.extend_from_slice(self.row(y as u32).get(r.x as usize * 4..r.right() as usize * 4).unwrap_or(&[])); }
        Canvas { w: r.w as u32, h: r.h as u32, data }
    }
    /// Lays another one over it.
    pub fn lay(&mut self, o: &Canvas, x: i32, y: i32) {
        let part = self.inside(Rect::new(x, y, o.w as i32, o.h as i32));
        for to in part.y..part.bottom() {
            let from = o.row((to - y) as u32).get((part.x - x) as usize * 4..(part.right() - x) as usize * 4);
            let at = (to as usize * self.w as usize + part.x as usize) * 4;
            if let (Some(f), Some(t)) = (from, self.data.get_mut(at..at + part.w as usize * 4)) { t.copy_from_slice(f); }
        }
    }
    /// Where the two are not the same, larger than a text cursor. Every fourth row is looked at.
    pub fn differs(&self, o: &Canvas) -> Option<Rect> {
        if (self.w, self.h) != (o.w, o.h) { return Some(Rect::new(0, 0, self.w as i32, self.h as i32)); }
        let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, -1, -1);
        for y in (0..self.h).step_by(4) {
            let (a, c) = (self.row(y), o.row(y));
            if a == c { continue; }
            let differ = |p: &(&[u8; 4], &[u8; 4])| (0..3).any(|k| p.0[k].abs_diff(p.1[k]) > 8);
            let points = || a.as_chunks::<4>().0.iter().zip(c.as_chunks::<4>().0);
            let (Some(first), Some(last)) = (points().position(|p| differ(&p)), points().rposition(|p| differ(&p))) else { continue };
            (l, t, r, b) = (l.min(first as i32), t.min(y as i32), r.max(last as i32), y as i32);
        }
        let found = Rect::new(l, t, r - l + 1, b - t + 4);
        (r >= 0 && found.w > 4).then_some(found)
    }
    /// So that its longest side is at most this long. Every point becomes the middle of those it stands for, so that small letters can be read.
    pub fn smaller(self, longest: u32) -> Canvas {
        let is = self.w.max(self.h);
        if is <= longest || longest == 0 { return self; }
        let to = |v: u32| ((v as u64 * longest as u64 + is as u64 / 2) / is as u64).max(1) as u32;
        self.sized(to(self.w), to(self.h))
    }
    pub fn sized(&self, w: u32, h: u32) -> Canvas {
        if self.w == 0 || self.h == 0 { return Canvas::new(w, h); }
        let mut out = Canvas::new(w, h);
        // For each column of the new one: where it begins in the old one, and what share each of them has, in 256ths.
        let shares = |old: u32, new: u32| -> Vec<(usize, Vec<u32>)> {
            (0..new).map(|i| {
                let (a, b) = (i as f64 * old as f64 / new as f64, (i + 1) as f64 * old as f64 / new as f64);
                let from = (a as usize).min(old as usize - 1);
                let to = (b.ceil() as usize).clamp(from + 1, old as usize);
                let mut v: Vec<u32> = (from..to).map(|x| ((((x + 1) as f64).min(b) - (x as f64).max(a)).max(0.0) / (b - a) * 256.0).round() as u32).collect();
                // They are together exactly one, or white would not stay white.
                let sum: u32 = v.iter().sum();
                if let Some(m) = v.iter_mut().max() { *m = (*m + 256).saturating_sub(sum); }
                (from, v)
            }).collect()
        };
        let (across, down) = (shares(self.w, w), shares(self.h, h));
        let hands = if self.data.len() > 6_000_000 { std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 6)) } else { 1 };
        let each = (h as usize).div_ceil(hands).max(1);
        let line = w as usize * 4;
        std::thread::scope(|s| {
            for (part, rows) in out.data.chunks_mut(each * line).zip(down.chunks(each)) {
                let (across, me) = (&across, &*self);
                let mut work = move || {
                    let mut sum = vec![0u32; w as usize * 3];
                    for (to, (from, weights)) in part.chunks_mut(line).zip(rows) {
                        sum.fill(0);
                        for (n, wy) in weights.iter().enumerate() {
                            let points = me.row((from + n) as u32).as_chunks::<4>().0;
                            for (t, (x, share)) in sum.as_chunks_mut::<3>().0.iter_mut().zip(across) {
                                let mut c = [0u32; 3];
                                for (p, wx) in points.iter().skip(*x).zip(share) { for k in 0..3 { c[k] += p[k] as u32 * wx; } }
                                for k in 0..3 { t[k] += c[k] * wy; }
                            }
                        }
                        for (t, c) in to.as_chunks_mut::<4>().0.iter_mut().zip(sum.as_chunks::<3>().0) { for k in 0..3 { t[k] = ((c[k] + (1 << 15)) >> 16).min(255) as u8; } }
                    }
                };
                // Where Windows has no thread to give, those rows stay black: better than the end of the program.
                if hands == 1 { work(); } else { let _ = std::thread::Builder::new().spawn_scoped(s, work); }
            }
        });
        out
    }
    /// Lets Windows' own drawing work on it.
    fn draw(&mut self, f: impl FnOnce(HDC)) {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = info(self.w, self.h);
            let mut bits = std::ptr::null_mut();
            if let Ok(b) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                if !bits.is_null() {
                    let old = SelectObject(dc, b.into());
                    // SAFETY: Windows has made room for exactly so many points of four bytes.
                    std::ptr::copy_nonoverlapping(self.data.as_ptr(), bits as *mut u8, self.data.len());
                    f(dc);
                    let _ = GdiFlush();
                    std::ptr::copy_nonoverlapping(bits as *const u8, self.data.as_mut_ptr(), self.data.len());
                    SelectObject(dc, old);
                }
                let _ = DeleteObject(b.into());
            }
            let _ = DeleteDC(dc);
        }
    }
    /// A thin frame round each thing and its number at a corner of it. Those that would lie on another number are moved, or left out.
    pub fn number(&mut self, things: &[(u32, Rect)]) {
        let whole = Rect::new(0, 0, self.w as i32, self.h as i32);
        let mut taken: Vec<Rect> = Vec::new();
        self.draw(|dc| unsafe {
            let font = CreateFontW(-12, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, windows::core::w!("Segoe UI"));
            let (old, ground, frame) = (SelectObject(dc, font.into()), CreateSolidBrush(COLORREF(0x0000_E6FF)), CreateSolidBrush(COLORREF(0x0000_60E0)));
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0));
            for (n, r) in things {
                let seen = r.both(&whole);
                if seen.w < 4 || seen.h < 4 { continue; }
                let (w, h) = (n.to_string().len() as i32 * 7 + 4, 14);
                // A row in a list is mostly empty, and its words begin at the left: there the number goes before it, and else over it.
                let (before, over) = ((r.x - w, r.y + (r.h - h).max(0) / 2), (r.x, r.y - h));
                let places = if r.w > r.h * 6 && r.h < 40 { [before, over, (r.right() - w, r.y), (r.x, r.y)] } else { [over, before, (r.right() - w, r.y), (r.x, r.bottom())] };
                let Some(at) = places.iter().map(|p| Rect::new(p.0.clamp(0, (whole.w - w).max(0)), p.1.clamp(0, (whole.h - h).max(0)), w, h)).find(|p| !taken.iter().any(|t| !t.both(p).is_empty())) else { continue };
                FrameRect(dc, &RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }, frame);
                let mut b = RECT { left: at.x, top: at.y, right: at.right(), bottom: at.bottom() };
                FillRect(dc, &b, ground);
                let mut t: Vec<u16> = n.to_string().encode_utf16().collect();
                DrawTextW(dc, &mut t, &mut b, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
                taken.push(at);
            }
            SelectObject(dc, old);
            for o in [font.into(), ground.into(), frame.into()] { let _ = DeleteObject(o); }
        });
    }
    /// From a file of any kind that Windows can open.
    pub fn unpacked(file: &[u8]) -> Result<Canvas> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(file)?;
            let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let to = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGR, &frame)?;
            let (mut w, mut h) = (0, 0);
            to.GetSize(&mut w, &mut h)?;
            if w > 16_000 || h > 16_000 { return Err(windows::core::Error::empty()); }
            let mut c = Canvas::new(w, h);
            to.CopyPixels(std::ptr::null(), w * 4, &mut c.data)?;
            Ok(c)
        }
    }
    /// What a picture file shows: upright, on white where it lets through, and with its longest side at most this long. A photo from a phone mostly lies on its side and is many times what it takes
    /// to see what is on it. The second says whether anything was done to it.
    pub fn of_file(file: &[u8], longest: u32) -> Result<(Canvas, bool)> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(file)?;
            let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            if w == 0 || h == 0 { return Err(windows::core::Error::empty()); }
            let most = w.max(h);
            let to = |v: u32| if most <= longest { v } else { ((v as u64 * longest as u64 / most as u64) as u32).max(1) };
            let small = wic.CreateBitmapScaler()?;
            small.Initialize(&frame, to(w), to(h), WICBitmapInterpolationModeFant)?;
            let turn = frame.GetMetadataQueryReader().and_then(|q| { let mut v = PROPVARIANT::default(); q.GetMetadataByName(w!("System.Photo.Orientation"), &mut v).map(|()| v) }).ok().and_then(|v| u16::try_from(&v).ok());
            let turn = match turn { Some(3) => WICBitmapTransformRotate180, Some(6) => WICBitmapTransformRotate90, Some(8) => WICBitmapTransformRotate270, _ => WICBitmapTransformRotate0 };
            let up = wic.CreateBitmapFlipRotator()?;
            // It goes through it in another order than it is packed in, so it is unpacked first.
            up.Initialize(&wic.CreateBitmapFromSource(&small, WICBitmapCacheOnLoad)?, turn)?;
            let out = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &up)?;
            let (mut wide, mut high) = (0, 0);
            out.GetSize(&mut wide, &mut high)?;
            let mut c = Canvas::new(wide, high);
            out.CopyPixels(std::ptr::null(), wide * 4, &mut c.data)?;
            for p in c.data.as_chunks_mut::<4>().0 { if p[3] != 255 { let a = p[3] as u32; for v in &mut p[..3] { *v = ((*v as u32 * a + 255 * (255 - a)) / 255) as u8; } p[3] = 255; } }
            Ok((c, most > longest || turn != WICBitmapTransformRotate0))
        }
    }
    /// JPEG with this quality, or PNG.
    pub fn packed(&self, quality: Option<u8>) -> Result<Vec<u8>> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = CreateStreamOnHGlobal(Default::default(), true)?;
            let encoder = wic.CreateEncoder(if quality.is_some() { &GUID_ContainerFormatJpeg } else { &GUID_ContainerFormatPng }, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut options): (Option<IWICBitmapFrameEncode>, Option<IPropertyBag2>) = (None, None);
            encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            if let (Some(q), Some(o)) = (quality, &options) {
                let mut name = wf_base::text::wide("ImageQuality");
                let what = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
                let mut v = VARIANT::default();
                (*v.Anonymous.Anonymous).vt = VT_R4;
                (*v.Anonymous.Anonymous).Anonymous.fltVal = q.clamp(1, 100) as f32 / 100.0;
                let _ = o.Write(1, &what, &v);
            }
            frame.Initialize(options.as_ref())?;
            frame.SetSize(self.w, self.h)?;
            let mut format = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut format)?;
            let line = (self.w as usize * 3).next_multiple_of(4);
            let mut three = vec![0u8; line * self.h as usize];
            for (to, from) in three.chunks_mut(line).zip(self.data.chunks(self.w as usize * 4)) { for (t, f) in to.as_chunks_mut::<3>().0.iter_mut().zip(from.as_chunks::<4>().0) { *t = [f[0], f[1], f[2]]; } }
            frame.WritePixels(self.h, line as u32, &three)?;
            frame.Commit()?;
            encoder.Commit()?;
            let mut size = 0;
            stream.Seek(0, windows::Win32::System::Com::STREAM_SEEK_CUR, Some(&mut size))?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut out = vec![0u8; size as usize];
            let mut n = 0;
            stream.Read(out.as_mut_ptr() as *mut _, size as u32, Some(&mut n)).ok()?;
            out.truncate(n as usize);
            Ok(out)
        }
    }
}
fn info(w: u32, h: u32) -> BITMAPINFO { BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() } }

/// Has something drawn into a picture of this size, and brings the points home. None when Windows would not.
pub(crate) fn drawn(w: u32, h: u32, f: impl FnOnce(HDC, HDC) -> bool) -> Option<Canvas> {
    if w == 0 || h == 0 || w > 32_000 || h > 32_000 { return None; }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let mut out = None;
        if let Ok(b) = CreateDIBSection(Some(dc), &info(w, h), DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, b.into());
            if !bits.is_null() && f(dc, screen) {
                let _ = GdiFlush();
                // SAFETY: as above.
                out = Some(Canvas { w, h, data: std::slice::from_raw_parts(bits as *const u8, w as usize * h as usize * 4).to_vec() });
            }
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}

/// What is left of one place when others lie over it.
pub(crate) fn rest_of(r: Rect, over: &[Rect]) -> Vec<Rect> {
    let mut left = vec![r];
    for o in over {
        left = left.into_iter().flat_map(|r| {
            let b = r.both(o);
            if b.is_empty() { return vec![r]; }
            [Rect::new(r.x, r.y, r.w, b.y - r.y), Rect::new(r.x, b.bottom(), r.w, r.bottom() - b.bottom()), Rect::new(r.x, b.y, b.x - r.x, b.h), Rect::new(b.right(), b.y, r.right() - b.right(), b.h)].into_iter().filter(|p| !p.is_empty()).collect()
        }).collect();
        if left.len() > 400 { return vec![r]; }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    fn striped(w: u32, h: u32) -> Canvas { let mut c = Canvas::new(w, h); for (i, p) in c.data.as_chunks_mut::<4>().0.iter_mut().enumerate() { let v = if (i as u32 % w) % 2 == 0 { 200 } else { 100 }; *p = [v, v, v, 0]; } c }
    #[test]
    fn smaller_is_the_middle_of_what_was_there() {
        let c = striped(400, 100).smaller(200);
        assert_eq!((c.w, c.h), (200, 50));
        assert!(c.data.as_chunks::<4>().0.iter().all(|p| (149..=151).contains(&p[0])), "{:?}", &c.data[..8]);
        let mut white = Canvas::new(2600, 1700);
        white.data.fill(255);
        let s = white.smaller(1000);
        assert_eq!((s.w, s.h), (1000, 654));
        assert!(s.data.as_chunks::<4>().0.iter().all(|p| p[..3] == [255, 255, 255]), "white stays white");
    }
    #[test]
    fn black_and_cut_and_lay_keep_to_their_places() {
        let mut c = striped(10, 10);
        c.black(Rect::new(-5, 8, 9, 50));
        assert_eq!(c.data[(8 * 10 + 3) * 4], 0);
        assert_ne!(c.data[(8 * 10 + 4) * 4], 0);
        assert_ne!(c.data[(7 * 10) * 4], 0);
        let part = c.clone().cut(Rect::new(2, 7, 100, 100));
        assert_eq!((part.w, part.h, part.data.len()), (8, 3, 96));
        let mut to = Canvas::new(4, 4);
        to.lay(&part, -1, 3); to.lay(&part, 3, -2); to.lay(&part, 90, 90);
        assert!(to.data.iter().any(|b| *b != 0));
    }
    #[test]
    fn sees_what_is_different_but_not_a_text_cursor() {
        let a = striped(200, 100);
        assert_eq!(a.differs(&a), None);
        let mut b = a.clone();
        b.black(Rect::new(50, 20, 2, 16));
        assert_eq!(a.differs(&b), None);
        b.black(Rect::new(100, 60, 40, 20));
        let d = a.differs(&b).unwrap();
        assert!(d.has(120, 70) && d.w <= 100, "{d:?}");
    }
    #[test]
    fn packs_as_jpeg_and_png() {
        let _ = windows::core::init_mta();
        let mut c = striped(320, 200);
        c.number(&[(12, Rect::new(20, 40, 100, 30)), (13, Rect::new(20, 40, 100, 30)), (14, Rect::new(-50, -50, 10, 10))]);
        assert!(c.data.as_chunks::<4>().0.iter().any(|p| p[..3] == [0xFF, 0xE6, 0]) || c.data.as_chunks::<4>().0.iter().any(|p| p[..3] == [0, 0xE6, 0xFF]));
        let (small, large, png) = (c.packed(Some(30)).unwrap(), c.packed(Some(95)).unwrap(), c.packed(None).unwrap());
        let back = Canvas::unpacked(&png).unwrap();
        assert!((back.w, back.h) == (320, 200) && back.data.as_chunks::<4>().0.iter().zip(c.data.as_chunks::<4>().0).all(|(a, b)| a[..3] == b[..3]) && Canvas::unpacked(&small[..40]).is_err() && Canvas::unpacked(b"no picture").is_err());
        assert!(small.starts_with(&[0xFF, 0xD8]) && png.starts_with(b"\x89PNG") && small.len() < large.len(), "{} {} {}", small.len(), large.len(), png.len());
    }
    #[test]
    fn a_picture_file_comes_upright_and_no_larger_than_it_has_to_be() {
        let _ = windows::core::init_mta();
        // Red at the left, blue at the right.
        let mut c = Canvas::new(2000, 1000);
        for (i, p) in c.data.as_chunks_mut::<4>().0.iter_mut().enumerate() { *p = if i % 2000 < 1000 { [0, 0, 255, 0] } else { [255, 0, 0, 0] }; }
        let jpeg = c.packed(Some(90)).unwrap();
        let (small, is_changed) = Canvas::of_file(&jpeg, 500).unwrap();
        assert!((small.w, small.h, is_changed) == (500, 250, true) && small.data[2] > 200 && small.data[(250 * 500 - 1) * 4] > 200);
        // As a phone writes it that was held upright: the picture lies on its side, and a note says so.
        let note = [&[0xFF, 0xE1, 0, 34][..], b"Exif\0\0II*\0", &[8, 0, 0, 0, 1, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]].concat();
        let (up, _) = Canvas::of_file(&[&jpeg[..2], &note, &jpeg[2..]].concat(), 500).unwrap();
        assert!((up.w, up.h) == (250, 500) && up.data[2] > 200 && up.data[(250 * 500 - 1) * 4] > 200, "{}x{}", up.w, up.h);
        // What will do as it is goes as it is, and what is no picture is none.
        let png = striped(320, 200).packed(None).unwrap();
        assert!(crate::picture_of(&png, 1280).unwrap() == png && crate::picture_of(&png, 100).unwrap().starts_with(&[0xFF, 0xD8]) && crate::picture_of(b"%PDF-1.7 and more", 1280).is_none());
    }
    #[test]
    fn what_lies_under_others() {
        let r = Rect::new(0, 0, 100, 100);
        assert_eq!(rest_of(r, &[Rect::new(-5, -5, 200, 200)]), []);
        let left = rest_of(r, &[Rect::new(25, 25, 50, 50), Rect::new(500, 0, 5, 5)]);
        assert_eq!(left.iter().map(|r| r.w * r.h).sum::<i32>(), 7500);
        assert_eq!(rest_of(r, &[]), [r]);
    }
}
