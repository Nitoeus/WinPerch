//! Colours and drawing helpers shared by the perch and dock.

use crate::gfx::{Color, Rect};
#[cfg(test)]
use crate::gfx::Gfx;
use crate::{flow, i18n, size, sys};

/// One day in seconds.
pub const DAY: i64 = 86_400;

/// Colours a note can have; they are laid thinly over the theme.
pub const NOTE_COLORS: [u32; 5] = [0xFFC61A, 0xFF6FA5, 0x3E9BFF, 0x3CC46A, 0x9B6BFF];

/// Colour set. Follows the Windows app theme.
pub struct Theme {
    /// Colour of the glass; text on the accent uses it too.
    pub surface: Color,
    pub ink: Color,
    pub dim: Color,
    pub late: Color,
    /// Colour of cards, lines and accents blended into the background.
    pub veil: Color,
    pub light: bool,
}

/// Text and warning colours are those of Windows 11.
const DARK: Theme = Theme {
    surface: Color::hex(0x202020),
    ink: Color::hex(0xFFFFFF),
    dim: Color(1.0, 1.0, 1.0, 0.77),
    late: Color::hex(0xFF99A4),
    veil: Color::hex(0xFFFFFF),
    light: false,
};

const LIGHT: Theme = Theme {
    surface: Color::hex(0xF3F3F3),
    ink: Color::hex(0x1A1A1A),
    dim: Color::hex(0x5D5D5D),
    late: Color::hex(0xC42B1C),
    veil: Color::hex(0x000000),
    light: true,
};

/// Order of a theme's colours in a `flow::Set`.
#[derive(Clone, Copy)]
pub enum Part {
    Surface,
    Ink,
    Dim,
    Late,
    Veil,
    Card,
    Board,
    Accent,
    Glass,
}

/// Final colours of the chosen theme.
fn plain(dark: bool) -> Theme {
    Theme { surface: size::surface(size::ground(), !dark), ..if dark { DARK } else { LIGHT } }
}

/// The same, all together.
pub fn set(dark: bool) -> flow::Set {
    let t = plain(dark);
    [t.surface, t.ink, t.dim, t.late, t.veil, t.plain_card(), t.plain_board(), t.plain_accent(), t.plain_glass()]
}

/// Windows dark/light choice and the user's theme together, as they are at this moment.
pub fn theme(dark: bool) -> Theme {
    let t = plain(dark);
    let now = |p: Part, c| flow::at(p as usize, c);
    Theme { surface: now(Part::Surface, t.surface), ink: now(Part::Ink, t.ink), dim: now(Part::Dim, t.dim), late: now(Part::Late, t.late), veil: now(Part::Veil, t.veil), light: t.light }
}

impl Theme {
    /// The theme's background once the colours have settled; other colours are matched to it.
    pub fn ground(&self) -> Color {
        size::surface(size::ground(), self.light)
    }

    fn plain_accent(&self) -> Color {
        size::accent_on(size::accent(), self.ground(), self.light)
    }

    /// Accent colour chosen by the user.
    pub fn accent(&self) -> Color {
        flow::at(Part::Accent as usize, self.plain_accent())
    }

    fn plain_card(&self) -> Color {
        // As in Windows, cards on a light background are lighter than it. On pure white nothing is.
        let base = plain(!self.light);
        if self.light && self.ground().contrast(WHITE) > 1.05 { WHITE.a(0.7) } else { base.veil.a(if self.light { 0.05 } else { 0.08 }) }
    }

    /// Small filled places: a badge, a button that is on.
    pub fn card(&self) -> Color {
        flow::at(Part::Card as usize, self.plain_card())
    }

    fn plain_board(&self) -> Color {
        WHITE.a(if self.light { 0.72 } else { 0.065 })
    }

    /// Filling of the cards in `plate`; their shadow sets them apart, so it may be white on white.
    pub fn board(&self) -> Color {
        flow::at(Part::Board as usize, self.plain_board())
    }

    /// Thin line around glass bodies; barely there.
    pub fn edge(&self) -> Color {
        self.veil.a(0.07)
    }

    /// Under the cursor. Shines briefly when clicked.
    pub fn hover(&self) -> Color {
        self.veil.a(if self.light { 0.055 } else { 0.08 } * (1.0 + 1.8 * flow::pressed()))
    }

    fn plain_glass(&self) -> Color {
        let ground = self.ground();
        let like_windows = size::ground() == size::LIKE_WINDOWS;
        // If transparency is off in Windows, no blur is drawn; the background darkens so text stays readable.
        if !sys::transparency() {
            return ground.a(if like_windows { 1.0 } else { 0.94 });
        }
        // What is behind takes over the theme's own colour quickly, and Windows' own glass is almost solid. The
        // end of the slider still shows what is behind.
        let clear = size::factor(size::GLASS);
        let more = (clear - 0.5).max(0.0) * 0.6;
        ground.a(1.0 - more - clear * if like_windows { 0.12 } else { 0.24 })
    }
}

const WHITE: Color = Color::hex(0xFFFFFF);

/// Colour laid over the blur.
pub fn glass(t: &Theme) -> Color {
    flow::at(Part::Glass as usize, t.plain_glass())
}

pub fn percent(v: f32) -> String {
    let n = (v * 100.0).round() as i32;
    i18n::tf("common.percent", &[("n", &n)])
}

pub fn speaker_icon(level: f32, muted: bool) -> char {
    match level {
        _ if muted => '\u{E74F}',
        ..0.34 => '\u{E993}',
        ..0.67 => '\u{E994}',
        _ => '\u{E995}',
    }
}

/// Cursor position on the slider, 0..1.
pub fn part(r: Rect, x: f32) -> f32 {
    ((x - r.x) / r.w).clamp(0.0, 1.0)
}

/// Pictures of a motion from `a` to `b`, a twentieth of a second apart: `name-0`, `name-1`...
#[cfg(test)]
pub fn film(name: &str, w: f32, h: f32, shots: usize, a: impl Fn(&mut Gfx), b: impl Fn(&mut Gfx)) {
    let mut all = crate::glide::Glides::default();
    for i in 0..=shots {
        snapshot(&format!("{name}-{i}"), w, h, |g| {
            crate::glide::begin(std::mem::take(&mut all), if i > 1 { 0.05 } else { 0.0 });
            if i == 0 { a(g) } else { b(g) }
            all = crate::glide::end();
        });
    }
}

/// Writes the drawing as BMP into `target/screens` without showing a window. `WINPERCH_TEST_ONLY=home,controls` draws
/// only those whose names begin so.
#[cfg(test)]
pub fn snapshot(name: &str, w: f32, h: f32, paint: impl FnOnce(&mut Gfx)) {
    const S: f32 = 1.5;
    if std::env::var("WINPERCH_TEST_ONLY").is_ok_and(|only| !only.split(',').any(|o| name.starts_with(o))) {
        return;
    }
    let (pw, ph) = ((w * S) as u32, (h * S) as u32);
    let mut px = pixels(pw, ph, S, paint);
    // The glass is translucent: a sloped colour stands in for the desktop beneath it.
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let down = (i as u32 / pw) as f32 / ph as f32;
        for (c, (top, low)) in [(110.0, 130.0), (45.0, 110.0), (70.0, 190.0)].into_iter().enumerate() {
            let back: f32 = top + (low - top) * down;
            p[c] = (p[c] as f32 + back * (255 - p[3]) as f32 / 255.0).min(255.0) as u8;
        }
        p[3] = 255;
    }
    assert!(px.chunks_exact(4).any(|p| p[..3] != px[..3]), "{name} boş çizildi");
    let mut bmp = b"BM".to_vec();
    for v in [54 + px.len() as u32, 0, 54, 40, pw, (-(ph as i32)) as u32, 1 | 32 << 16, 0, px.len() as u32, 0, 0, 0, 0] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend(px);
    let dir = std::path::Path::new("target/screens");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{name}.bmp")), bmp).unwrap();
}

/// The drawing as pixels, without showing a window.
#[cfg(test)]
pub fn pixels(w: u32, h: u32, scale: f32, paint: impl FnOnce(&mut Gfx)) -> Vec<u8> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    thread_local!(static QUEUE: windows::System::DispatcherQueueController = crate::window::glass_queue().unwrap());
    QUEUE.with(|_| ());
    let window = unsafe { CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, windows::core::w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }.unwrap();
    let mut g = Gfx::new(window, w, h, scale).unwrap();
    g.begin();
    paint(&mut g);
    let px = g.finish_to_pixels(w, h).unwrap();
    drop(g);
    unsafe { DestroyWindow(window) }.unwrap();
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_in_both_themes() {
        for t in [&DARK, &LIGHT] {
            for c in [t.ink, t.dim, t.late].into_iter().chain(size::ACCENTS.map(|a| a[t.light as usize])) {
                assert!(c.contrast(t.surface) >= 4.5, "{c:?}");
            }
        }
        for c in [[1.0, 1.0, 0.2], [0.4, 1.0, 0.5], [0.9, 0.5, 0.45], [0.5, 0.55, 1.0]] {
            let [r, g, b] = c;
            assert!(Color(r, g, b, 1.0).readable_on(LIGHT.surface, true).contrast(LIGHT.surface) >= 4.5, "{c:?}");
        }
    }
}
