//! Look of the picture editor: sizes, clickable places, drawing. Does not change state.

use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::i18n;
use crate::image::Pixels;
use crate::marks::Shape;
use crate::measure::R_MEDIUM;
use crate::plate;
use crate::theme::{Theme, glass};

const PAD: f32 = 14.0;
const BAR: f32 = 56.0;
const BUTTON: f32 = 34.0;
const GAP: f32 = 6.0;
/// The toolbar needs this much.
const LEAST: (f32, f32) = (866.0, 260.0);
const RADIUS: f32 = 18.0;

const LABEL: Font = Font::new(120, 500);

/// Colours to draw with, seen on most pictures.
pub const COLORS: [u32; 5] = [0xFF3B30, 0xFFCC00, 0x34C759, 0x0A84FF, 0x111111];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Tool(Shape),
    Color(usize),
    Undo,
    Text,
    Save,
    Close,
}

pub struct Scene<'a> {
    pub size: (f32, f32),
    pub picture: &'a Pixels,
    /// Where the picture stands.
    pub at: Rect,
    pub tool: Shape,
    pub color: usize,
    pub hover: Option<Part>,
    /// There is something to undo.
    pub marked: bool,
    /// Message in place of the colours and undo.
    pub note: Option<&'a str>,
}

/// Room left for the picture in a window at most this large.
pub fn room(most: (f32, f32)) -> (f32, f32) {
    (most.0 - 2.0 * PAD, most.1 - BAR - PAD)
}

/// Size of the window for a picture of this size, and the picture's place in it.
pub fn place(picture: (f32, f32)) -> ((f32, f32), Rect) {
    let (w, h) = ((picture.0 + 2.0 * PAD).max(LEAST.0).ceil(), (picture.1 + BAR + PAD).max(LEAST.1).ceil());
    ((w, h), Rect::new((w - picture.0) / 2.0, BAR + (h - BAR - PAD - picture.1) / 2.0, picture.0, picture.1))
}

/// Buttons, from the left and from the right.
pub fn parts(w: f32) -> Vec<(Rect, Part)> {
    let y = (BAR - BUTTON) / 2.0;
    let mut all = Vec::new();
    let mut x = PAD;
    for (width, part) in [(72.0, Part::Tool(Shape::Arrow)), (84.0, Part::Tool(Shape::Box)), (104.0, Part::Tool(Shape::Blur))] {
        all.push((Rect::new(x, y, width, BUTTON), part));
        x += width + GAP;
    }
    x += 6.0;
    for i in 0..COLORS.len() {
        all.push((Rect::new(x, y, 28.0, BUTTON), Part::Color(i)));
        x += 28.0;
    }
    all.push((Rect::new(x + 10.0, y, 98.0, BUTTON), Part::Undo));
    let mut x = w - PAD;
    for (width, part) in [(BUTTON, Part::Close), (98.0, Part::Save), (144.0, Part::Text)] {
        x -= width;
        all.push((Rect::new(x, y, width, BUTTON), part));
        x -= GAP;
    }
    all
}

/// The message stands in place of the colours and undo.
pub fn covered(p: Part, noted: bool) -> bool {
    noted && matches!(p, Part::Color(_) | Part::Undo)
}

fn face(p: Part) -> (char, &'static str) {
    match p {
        Part::Tool(Shape::Arrow) => ('\u{E72A}', i18n::t("editor.view.arrow")),
        Part::Tool(Shape::Box) => ('\u{E739}', i18n::t("editor.view.box")),
        Part::Tool(Shape::Blur) => ('\u{ED1A}', i18n::t("editor.view.blur")),
        Part::Undo => ('\u{E7A7}', i18n::t("editor.view.undo")),
        Part::Text => ('\u{E8D2}', i18n::t("editor.view.copy_text")),
        Part::Save => ('\u{E74E}', i18n::t("editor.view.save")),
        Part::Color(_) | Part::Close => ('\u{E711}', ""),
    }
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    let all = Rect::new(0.0, 0.0, s.size.0, s.size.1);
    // The picture is judged on it: more solid than the perch.
    let ground = glass(t);
    g.body(all, RADIUS, 0.0, Color(ground.0, ground.1, ground.2, ground.3.max(0.85)));
    g.image(s.picture, s.at, 0.0);
    for (r, part) in parts(s.size.0).into_iter().filter(|(_, p)| !covered(*p, s.note.is_some())) {
        button(g, t, s, r, part);
    }
    if let Some(note) = s.note {
        let (from, to) = (290.0, s.size.0 - 300.0);
        g.text(note, Rect::new(from, 0.0, to - from, BAR), LABEL.align(Align::Center), t.ink);
    }
}

fn button(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, part: Part) {
    let over = s.hover == Some(part);
    if let Part::Color(i) = part {
        let side = if s.color == i { 20.0 } else { 16.0 };
        let c = Rect::new(r.x + (r.w - side) / 2.0, r.y + (r.h - side) / 2.0, side, side);
        g.fill(c, side / 2.0, Color::hex(COLORS[i]));
        if s.color == i || over {
            g.stroke(c.inset(-3.0), side, 1.5, if s.color == i { t.ink } else { t.accent().a(0.5) });
        } else {
            g.stroke(c, side, 1.0, t.veil.a(0.3));
        }
        return;
    }
    let (chosen, main) = (part == Part::Tool(s.tool), part == Part::Save);
    let faint = part == Part::Undo && !s.marked;
    let ground = match () {
        _ if main => t.accent().a(if over { 1.0 } else { 0.9 }),
        _ if chosen => plate::tint(t),
        _ if over && !faint => t.veil.a(0.12),
        _ => t.veil.a(0.05),
    };
    g.fill(r, R_MEDIUM, ground);
    let ink = if main { t.surface } else if faint { t.dim.a(0.4) } else { t.ink };
    let (icon, name) = face(part);
    if name.is_empty() {
        return g.icon(icon, r, 120, ink);
    }
    let w = g.width(name, LABEL);
    let x = r.x + (r.w - w - 24.0) / 2.0;
    g.icon(icon, Rect::new(x, r.y, 18.0, r.h), 140, if chosen { t.accent() } else { ink });
    g.text(name, Rect::new(x + 24.0, r.y, w + 4.0, r.h), LABEL, ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{Canvas, Mark, draw as mark};
    use crate::theme::{snapshot, theme};

    #[test]
    fn buttons_fit_and_the_picture_is_below_them() {
        for picture in [(10.0, 10.0), (700.0, 1.0), (1600.0, 900.0)] {
            let ((w, h), at) = place(picture);
            assert!(at.x >= PAD && at.x + at.w <= w - PAD + 0.01 && at.y >= BAR && at.y + at.h <= h - PAD + 0.01);
            let all = parts(w);
            for (i, (r, p)) in all.iter().enumerate() {
                assert!(r.x >= 0.0 && r.x + r.w <= w && r.y + r.h <= BAR, "{p:?}");
                assert!(all[i + 1..].iter().all(|(q, _)| r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01), "{p:?}");
            }
        }
        // A picture as large as the room makes a window as large as allowed.
        assert_eq!(place(room((1600.0, 900.0))).0, (1600.0, 900.0));
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn editor_screens() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        let (w, h) = (900u32, 420u32);
        let (sw, sh, sign) = crate::shot::tests::sign("Kart no: 4821 0093 7765");
        let mut px: Vec<u8> = (0..w * h).flat_map(|i| [235, 230 - (i / w / 6) as u8, 222, 255]).collect();
        for top in [60, 200] {
            for y in 0..sh.min(h - top) {
                let from = (y * sw * 4) as usize;
                let to = (((y + top) * w + 60) * 4) as usize;
                let n = (sw.min(w - 60) * 4) as usize;
                px[to..to + n].copy_from_slice(&sign[from..from + n]);
            }
        }
        let red = [0x30, 0x3B, 0xFF];
        for (shape, from, to) in [(Shape::Blur, (50.0, 195.0), (560.0, 275.0)), (Shape::Box, (45.0, 50.0), (570.0, 140.0)), (Shape::Arrow, (820.0, 360.0), (590.0, 150.0))] {
            mark(&mut Canvas { w, h, px: &mut px }, &Mark { shape, from, to, color: red }, 1.0);
        }
        let picture = Pixels::new(w, h, px);
        let (size, at) = place((w as f32, h as f32));
        for (name, dark, note) in [("editor", true, None), ("editor-light", false, None), ("editor-note", true, Some(i18n::t("files.ocr.text_copied")))] {
            snapshot(name, size.0, size.1, |g| draw(g, &theme(dark), &Scene { size, picture: &picture, at, tool: Shape::Arrow, color: 0, hover: Some(Part::Text), marked: true, note }));
        }
    }
}
