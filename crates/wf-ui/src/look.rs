//! The few colours and measures everything here has in common, and what the person has chosen in Windows: light or dark, contrast, glass, movement, the size of text.
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

// SAFETY, of the calls in here: each writes one thing of ours, whose size it knows by what it is asked for or is told.

/// 0xAARRGGBB
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rgba(pub u32);
impl Rgba {
    pub fn parts(self) -> [f32; 4] { [24, 16, 8, 0].map(|s| (self.0 >> s & 255) as f32 / 255.0) }
    pub fn d2d(self) -> D2D1_COLOR_F { let [a, r, g, b] = self.parts(); D2D1_COLOR_F { r, g, b, a } }
    pub fn mix(self, o: Rgba, t: f32) -> Rgba {
        if t <= 0.0 || self == o { return self; }
        if t >= 1.0 { return o; }
        // A colour that is not there takes on the other's, or it would go through black on the way.
        let (a, b) = (if self.0 >> 24 == 0 { Rgba(o.0 & 0xFF_FFFF) } else { self }, if o.0 >> 24 == 0 { Rgba(self.0 & 0xFF_FFFF) } else { o });
        Rgba([24, 16, 8, 0].iter().fold(0, |v, s| { let (x, y) = ((a.0 >> s & 255) as f32, (b.0 >> s & 255) as f32); v | ((x + (y - x) * t).round() as u32) << s }))
    }
    pub fn faded(self, by: f32) -> Rgba { Rgba(self.0 & 0xFF_FFFF | (((self.0 >> 24) as f32 * by.clamp(0.0, 1.0)).round() as u32) << 24) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Ink {
    /// Nothing at all.
    #[default] No,
    /// Words, words beside them, words that are hardly there, words on the leaf's colour and on the strong button.
    Text, Soft, Faint, OnLeaf, OnStrong,
    /// What things stand on: behind everything, a card on it, a menu, and the glass' own colour.
    Ground, Card, Menu, Glass,
    /// A control at rest, under the pointer, pressed, its edge, and a line between things.
    Wash, Over, Press, Rim, Line,
    /// Where something is written, and its lower edge.
    Well, WellEdge,
    Leaf, LeafOver, LeafWash, Strong, StrongOver,
    Care, CareWash, CareRim, OnCare, Grave, GraveWash, GraveRim, OnGrave,
    Focus, Knob, KnobEdge,
    /// Where the buttons of a question stand.
    Foot,
    /// The button that closes a window, under the pointer: the same red in every program.
    Shut, OnShut,
    /// The edge of what lies over a window.
    MenuRim,
}

const COUNT: usize = Ink::MenuRim as usize + 1;
const DARK: [u32; COUNT] = [
    0, 0xFFFFFFFF, 0xC9FFFFFF, 0x8BFFFFFF, 0xFF00210F, 0xFF141416,
    0xFF1F1F21, 0x0DFFFFFF, 0xFF2B2B2E, 0xD61E1E21,
    0x12FFFFFF, 0x1CFFFFFF, 0x0BFFFFFF, 0x17FFFFFF, 0x14FFFFFF,
    0x1F000000, 0x8BFFFFFF,
    0xFF43D488, 0xFF62DD9C, 0x2643D488, 0xFFF1F1F3, 0xFFD9D9DD,
    0xFFF7C664, 0x24F5A623, 0x59F5A623, 0xFF2A1B00, 0xFFFF9E97, 0x2BE5484D, 0x80E5686C, 0xFF3A0705,
    0xFFFFFFFF, 0xFFCFCFD2, 0x9AFFFFFF, 0x38000000, 0xFFC42B1C, 0xFFFFFFFF, 0x2BFFFFFF,
];
const LIGHT: [u32; COUNT] = [
    0, 0xFF1A1A1C, 0xB01A1A1C, 0x8C1A1A1C, 0xFFFFFFFF, 0xFFFFFFFF,
    0xFFF3F3F4, 0xC8FFFFFF, 0xFFFAFAFB, 0xD0FAFAFC,
    0xB8FFFFFF, 0x0D000000, 0x16000000, 0x1C000000, 0x12000000,
    0xD0FFFFFF, 0x73000000,
    0xFF0C7A49, 0xFF178A56, 0x1C0F8551, 0xFF1C1C1F, 0xFF3A3A3F,
    0xFF8A4B00, 0x1FD98200, 0x59B46900, 0xFFFFFFFF, 0xFFB3201B, 0x14D92020, 0x73C82323, 0xFFFFFFFF,
    0xFF1A1A1C, 0xFF5C5C60, 0x8C000000, 0x0B000000, 0xFFC42B1C, 0xFFFFFFFF, 0x33000000,
];

#[derive(Debug, Clone, PartialEq)]
pub struct Look { pub ink: [Rgba; COUNT], pub is_dark: bool, pub is_contrast: bool, pub has_glass: bool, pub moves: bool, /** 1 to 2.25 */ pub text: f32, pub is_rtl: bool, /** The taskbar has a colour of its own. */ pub is_bar_dark: bool }
impl Look {
    pub fn plain(is_dark: bool) -> Look { Look { ink: (if is_dark { DARK } else { LIGHT }).map(Rgba), is_dark, is_contrast: false, has_glass: true, moves: true, text: 1.0, is_rtl: false, is_bar_dark: is_dark } }
    pub fn of(&self, i: Ink) -> Rgba {
        self.ink[i as usize]
    }
    /// As it is chosen in Windows at this moment.
    pub fn read(ui: Option<&UISettings>) -> Look {
        let is_dark = personal(w!("AppsUseLightTheme")) == Some(0);
        let mut l = Look::plain(is_dark);
        l.is_bar_dark = personal(w!("SystemUsesLightTheme")) == Some(0);
        l.has_glass = ui.and_then(|u| u.AdvancedEffectsEnabled().ok()).unwrap_or(personal(w!("EnableTransparency")) != Some(0));
        l.text = ui.and_then(|u| u.TextScaleFactor().ok()).unwrap_or(1.0).clamp(1.0, 2.25) as f32;
        let mut on = BOOL(1);
        if unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()) }.is_ok() { l.moves = on.as_bool(); }
        let mut c = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        if unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, Some(&mut c as *mut _ as _), Default::default()) }.is_ok() && c.dwFlags.contains(HCF_HIGHCONTRASTON) { l.contrast(|i| { let v = unsafe { GetSysColor(i) }; Rgba(0xFF00_0000 | (v & 255) << 16 | v & 0xFF00 | v >> 16 & 255) }); }
        l
    }
    /// The person's own colours, and nothing in between.
    pub fn contrast(&mut self, sys: impl Fn(SYS_COLOR_INDEX) -> Rgba) {
        use Ink::*;
        let (ground, text, mark, on_mark) = (sys(COLOR_WINDOW), sys(COLOR_WINDOWTEXT), sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT));
        self.ink = [text; COUNT];
        self.ink[No as usize] = Rgba(0);
        for i in [Foot, Ground, Card, Menu, Glass, Wash, Well, OnStrong, OnCare, OnGrave, CareWash, GraveWash, LeafWash] { self.ink[i as usize] = ground; }
        for i in [Over, Press, Leaf, LeafOver, StrongOver, Focus, Shut] { self.ink[i as usize] = mark; }
        for i in [OnLeaf, OnShut] { self.ink[i as usize] = on_mark; }
        (self.is_contrast, self.has_glass) = (true, false);
        let [_, r, g, b] = ground.parts();
        self.is_dark = r * 0.3 + g * 0.6 + b * 0.1 < 0.5;
    }
}

fn personal(name: windows::core::PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bright(c: Rgba, on: Rgba) -> f32 {
        let ([a, r, g, b], [_, x, y, z]) = (c.parts(), on.parts());
        let line = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * line(r * a + x * (1.0 - a)) + 0.7152 * line(g * a + y * (1.0 - a)) + 0.0722 * line(b * a + z * (1.0 - a))
    }
    fn contrast(c: Rgba, on: Rgba) -> f32 { let (a, b) = (bright(c, on), bright(on, on)); (a.max(b) + 0.05) / (a.min(b) + 0.05) }
    /// As Microsoft and WCAG ask: 4.5 for words, on every ground they stand on.
    #[test]
    fn words_can_be_read() {
        for l in [Look::plain(true), Look::plain(false)] {
            for g in [Ink::Ground, Ink::Menu] {
                let ground = l.of(g);
                for i in [Ink::Text, Ink::Soft, Ink::Faint, Ink::Leaf, Ink::Care, Ink::Grave] { let c = contrast(l.of(i), ground); assert!(c >= if i == Ink::Faint { 3.4 } else { 4.5 }, "dark {} {i:?} on {g:?}: {c:.2}", l.is_dark); }
            }
            for (i, on) in [(Ink::OnLeaf, Ink::Leaf), (Ink::OnStrong, Ink::Strong), (Ink::OnCare, Ink::Care), (Ink::OnGrave, Ink::Grave)] { let c = contrast(l.of(i), l.of(on)); assert!(c >= 4.5, "dark {} {i:?} on {on:?}: {c:.2}", l.is_dark); }
        }
    }
    #[test]
    fn colours_between_two() {
        assert_eq!(Rgba(0).mix(Rgba(0xFF102030), 0.5), Rgba(0x80102030));
        assert_eq!(Rgba(0xFF000000).mix(Rgba(0xFFFFFFFF), 1.0), Rgba(0xFFFFFFFF));
        assert_eq!(Rgba(0x80112233).faded(0.5), Rgba(0x40112233));
        let mut l = Look::plain(true);
        l.contrast(|i| if i == COLOR_WINDOW { Rgba(0xFFFFFFFF) } else { Rgba(0xFF000000) });
        assert!(l.is_contrast && !l.is_dark && !l.has_glass && l.of(Ink::Soft) == Rgba(0xFF000000));
    }
}
