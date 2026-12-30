//! Look of the paint window: sizes, clickable places, drawing. Does not change state.

use super::brush::Shape;
use super::sheet::Sheet;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::i18n;
use crate::image::Pixels;
use crate::measure::{R_LARGE, R_MEDIUM, R_SMALL, SMALL};
use crate::plate;
use crate::theme::Theme;
use crate::tools::frame::BAR;
use crate::tools::parts::{LABEL, answers, outline, pill, question};

/// Second row: colours, thickness, zoom.
const ROW: f32 = 42.0;
const STRIP: f32 = 52.0;
const PAD: f32 = 10.0;
const SIDE: f32 = 34.0;
const SWATCH: f32 = 25.0;
pub const LEAST: (f32, f32) = (790.0, 540.0);

/// Colours to choose from; any other comes from the palette.
pub const COLORS: [u32; 12] = [0x111111, 0x7A7F87, 0xFFFFFF, 0xE5352B, 0xFF8A00, 0xFFCC00, 0x34B24A, 0x12A5A0, 0x1E88E5, 0x7E4FD8, 0xF062A8, 0x8A5A3C];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Marker,
    Eraser,
    Line,
    Arrow,
    Box,
    Ellipse,
    Fill,
    Text,
    Crop,
    Picker,
}

pub const TOOLS: [Tool; 11] = [Tool::Pen, Tool::Marker, Tool::Eraser, Tool::Line, Tool::Arrow, Tool::Box, Tool::Ellipse, Tool::Fill, Tool::Text, Tool::Crop, Tool::Picker];

impl Tool {
    pub fn shape(self) -> Option<Shape> {
        match self {
            Tool::Line => Some(Shape::Line),
            Tool::Arrow => Some(Shape::Arrow),
            Tool::Box => Some(Shape::Box),
            Tool::Ellipse => Some(Shape::Ellipse),
            _ => None,
        }
    }

    /// Thickness it starts with, in pixels; None if it has none.
    pub fn first_size(self) -> Option<f32> {
        match self {
            Tool::Pen | Tool::Line | Tool::Arrow | Tool::Box | Tool::Ellipse => Some(5.0),
            Tool::Marker => Some(22.0),
            Tool::Eraser => Some(30.0),
            Tool::Text => Some(36.0),
            Tool::Fill | Tool::Crop | Tool::Picker => None,
        }
    }

    /// Paints where the mouse goes.
    pub fn brush(self) -> bool {
        matches!(self, Tool::Pen | Tool::Marker | Tool::Eraser)
    }
}

/// Thinnest and thickest.
pub const SIZES: (f32, f32) = (1.0, 120.0);

/// The slider moves slowly among thin lines.
pub fn size_at(part: f32) -> f32 {
    (SIZES.0 + (SIZES.1 - SIZES.0) * part * part).round()
}

fn part_of(size: f32) -> f32 {
    ((size - SIZES.0) / (SIZES.1 - SIZES.0)).max(0.0).sqrt()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Tool(Tool),
    New,
    Open,
    Paste,
    Undo,
    Redo,
    Copy,
    Save,
    Color(usize),
    /// Opens the palette.
    More,
    Palette,
    /// Keeps the palette open.
    PaletteEdge,
    Size,
    Smaller,
    Larger,
    /// Whole picture or its real size.
    Fit,
    /// Finishes or drops what is being placed: text, a pasted picture, a crop.
    Apply,
    Cancel,
    SaveFirst,
    Discard,
    Stay,
}

const ANSWERS: [Part; 3] = [Part::SaveFirst, Part::Discard, Part::Stay];

pub struct Scene<'a> {
    pub size: (f32, f32),
    pub sheet: &'a Sheet,
    /// What the graphics card has not got yet.
    pub changed: Option<[u32; 4]>,
    pub at: Rect,
    /// Pixels are drawn as squares.
    pub sharp: bool,
    pub zoom: f32,
    pub tool: Tool,
    pub thick: Option<f32>,
    pub color: u32,
    pub hover: Option<Part>,
    pub note: Option<&'a str>,
    /// Something is being placed: `Apply` and `Cancel` are shown.
    pub placing: bool,
    /// Outline of what is being placed, in the window; `true`: the rest of the picture is darkened.
    pub outline: Option<(Rect, bool)>,
    /// Bar at the end of the text being typed: place and height.
    pub caret: Option<(f32, f32, f32)>,
    /// Circle of the brush: its middle and radius.
    pub ring: Option<(f32, f32, f32)>,
    pub palette: Option<&'a Pixels>,
    /// Unsaved work is about to be lost.
    pub asks: bool,
}

/// Where the picture is seen.
pub fn table(size: (f32, f32)) -> Rect {
    let y = BAR + ROW;
    Rect::new(STRIP, y, size.0 - STRIP - PAD, size.1 - y - PAD)
}

fn swatch(i: usize) -> Rect {
    Rect::new(STRIP + i as f32 * SWATCH, BAR + (ROW - SIDE) / 2.0, SWATCH, SIDE)
}

fn track() -> Rect {
    Rect::new(swatch(COLORS.len()).x + 58.0, BAR + ROW / 2.0 - 2.0, 120.0, 4.0)
}

/// Place on the thickness slider, 0..1.
pub fn along(x: f32) -> f32 {
    crate::theme::part(track(), x)
}

fn palette_card() -> Rect {
    let s = swatch(COLORS.len());
    Rect::new(s.x - 100.0, BAR + ROW, 264.0, 172.0)
}

pub fn palette_field() -> Rect {
    palette_card().inset(12.0)
}

/// Colour at a place in the palette, 0..1 each way: hue from left to right, white over the pure colour to black
/// from top to bottom, and greys in the last tenth.
pub fn palette_color(x: f32, y: f32) -> u32 {
    let pack = |c: [f32; 3]| c.iter().fold(0, |v, c| v << 8 | (c.clamp(0.0, 1.0) * 255.0).round() as u32);
    let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    if x > 0.9 {
        return pack([1.0 - y; 3]);
    }
    let hue = x / 0.9 * 6.0;
    let pure = [5.0, 3.0, 1.0].map(|n: f32| {
        let k = (n + hue) % 6.0;
        1.0 - k.min(4.0 - k).clamp(0.0, 1.0)
    });
    pack(pure.map(|c| if y < 0.5 { 1.0 - (1.0 - c) * y * 2.0 } else { c * (2.0 - y * 2.0) }))
}

pub fn palette_picture() -> std::sync::Arc<Pixels> {
    let (w, h) = (240, 148);
    let px = (0..w * h).flat_map(|i| {
        let c = palette_color((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
        [c as u8, (c >> 8) as u8, (c >> 16) as u8, 255]
    });
    Pixels::new(w, h, px.collect())
}

pub fn parts(size: (f32, f32), placing: bool, palette: bool, asks: bool) -> Vec<(Rect, Part)> {
    if asks {
        // Nothing else until it is answered.
        return answers(size).into_iter().zip(ANSWERS).collect();
    }
    let mut all = Vec::new();
    if palette {
        all.extend([(palette_field(), Part::Palette), (palette_card(), Part::PaletteEdge)]);
    }
    let y = (BAR - SIDE) / 2.0;
    let mut x = 186.0;
    for (part, w, gap) in [(Part::New, SIDE, 2.0), (Part::Open, SIDE, 2.0), (Part::Paste, SIDE, 14.0), (Part::Undo, SIDE, 2.0), (Part::Redo, SIDE, 14.0), (Part::Copy, SIDE, 6.0), (Part::Save, 98.0, 0.0)] {
        all.push((Rect::new(x, y, w, SIDE), part));
        x += w + gap;
    }
    all.extend(TOOLS.iter().enumerate().map(|(i, t)| (Rect::new((STRIP - SIDE) / 2.0, BAR + ROW + i as f32 * (SIDE + 3.0), SIDE, SIDE), Part::Tool(*t))));
    all.extend((0..COLORS.len()).map(|i| (swatch(i), Part::Color(i))));
    all.push((Rect { w: 36.0, x: swatch(COLORS.len()).x + 6.0, ..swatch(COLORS.len()) }, Part::More));
    let t = track();
    all.push((Rect::new(t.x - 8.0, BAR + (ROW - SIDE) / 2.0, t.w + 16.0, SIDE), Part::Size));
    let y = BAR + (ROW - SIDE) / 2.0;
    let right = size.0 - PAD;
    if placing {
        all.extend([(Rect::new(right - 92.0, y, 92.0, SIDE), Part::Cancel), (Rect::new(right - 190.0, y, 92.0, SIDE), Part::Apply)]);
    } else {
        all.extend([(Rect::new(right - SIDE, y, SIDE, SIDE), Part::Larger), (Rect::new(right - SIDE - 58.0, y, 58.0, SIDE), Part::Fit), (Rect::new(right - 2.0 * SIDE - 58.0, y, SIDE, SIDE), Part::Smaller)]);
    }
    all
}

fn icon(p: Part) -> Option<char> {
    Some(match p {
        Part::Tool(t) => match t {
            Tool::Pen => '\u{E76D}',
            Tool::Marker => '\u{E7E6}',
            Tool::Eraser => '\u{E75C}',
            Tool::Line => return None,
            Tool::Arrow => '\u{E72A}',
            Tool::Box => '\u{E739}',
            Tool::Ellipse => '\u{EA3A}',
            Tool::Fill => '\u{EB42}',
            Tool::Text => '\u{E8D2}',
            Tool::Crop => '\u{E7A8}',
            Tool::Picker => '\u{EF3C}',
        },
        Part::New => '\u{E7C3}',
        Part::Open => '\u{E838}',
        Part::Paste => '\u{E77F}',
        Part::Undo => '\u{E7A7}',
        Part::Redo => '\u{E7A6}',
        Part::Copy => '\u{E8C8}',
        Part::Save => '\u{E74E}',
        Part::Smaller => '\u{E71F}',
        Part::Larger => '\u{E8A3}',
        _ => return None,
    })
}

/// Its name, shown under the cursor.
fn name(p: Part) -> Option<(&'static str, &'static str)> {
    Some(match p {
        Part::Tool(t) => (
            match t {
                Tool::Pen => i18n::t("tools.paint.pen"),
                Tool::Marker => i18n::t("tools.paint.marker"),
                Tool::Eraser => i18n::t("tools.paint.eraser"),
                Tool::Line => i18n::t("tools.paint.line"),
                Tool::Arrow => i18n::t("editor.view.arrow"),
                Tool::Box => i18n::t("editor.view.box"),
                Tool::Ellipse => i18n::t("tools.paint.ellipse"),
                Tool::Fill => i18n::t("tools.paint.fill"),
                Tool::Text => i18n::t("tools.paint.text"),
                Tool::Crop => i18n::t("tools.paint.crop"),
                Tool::Picker => i18n::t("tools.paint.picker"),
            },
            "",
        ),
        Part::New => (i18n::t("tools.paint.new"), "Ctrl+N"),
        Part::Open => (i18n::t("tools.paint.open"), "Ctrl+O"),
        Part::Paste => (i18n::t("tools.paint.paste"), "Ctrl+V"),
        Part::Undo => (i18n::t("editor.view.undo"), "Ctrl+Z"),
        Part::Redo => (i18n::t("tools.paint.redo"), "Ctrl+Y"),
        Part::Copy => (i18n::t("tools.paint.copy"), "Ctrl+C"),
        Part::Save => (i18n::t("editor.view.save"), "Ctrl+S"),
        Part::More => (i18n::t("tools.paint.other_colour"), ""),
        Part::Size => (i18n::t("tools.paint.thickness"), ""),
        Part::Smaller => (i18n::t("tools.paint.zoom_out"), "Ctrl+-"),
        Part::Larger => (i18n::t("tools.paint.zoom_in"), "Ctrl++"),
        Part::Fit => (i18n::t("tools.paint.fit"), "Ctrl+0"),
        _ => return None,
    })
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    let table = table(s.size);
    g.fill(table, R_SMALL, t.veil.a(if t.light { 0.07 } else { 0.05 }));
    g.push_clip(table, R_SMALL);
    g.canvas(s.sheet.id, s.sheet.size(), &s.sheet.shown, s.changed, s.at, s.sharp);
    over_picture(g, t, s);
    g.pop_clip();
    let all = parts(s.size, s.placing, s.palette.is_some(), false);
    for (r, p) in &all {
        button(g, t, s, *r, *p);
    }
    if let Some(picture) = s.palette {
        let card = palette_card();
        g.fill(card, R_LARGE, t.surface);
        plate::card(g, t, card, R_LARGE);
        g.image(picture, palette_field(), R_SMALL);
    }
    if let Some(note) = s.note {
        pill(g, t, note, (table.x + table.w / 2.0, table.y + table.h - 46.0), table, LABEL);
    } else if let Some((r, p)) = all.iter().find(|(_, p)| s.hover == Some(*p) && s.palette.is_none() && !s.asks)
        && let Some((name, keys)) = name(*p)
    {
        let text = if *p == Part::Fit { format!("{name} · {} × {}", s.sheet.w, s.sheet.h) } else if keys.is_empty() { name.into() } else { format!("{name} · {keys}") };
        // Never over the colours: those of the title bar stand below them too.
        let at = if matches!(p, Part::Tool(_)) { (r.x + r.w + 12.0 + g.width(&text, SMALL) / 2.0 + 10.0, r.y + 4.0) } else { (r.x + r.w / 2.0, table.y + 4.0) };
        pill(g, t, &text, at, Rect::new(4.0, 0.0, s.size.0 - 8.0, s.size.1), SMALL);
    }
    if s.asks {
        question(g, t, s.size, ANSWERS.iter().position(|a| s.hover == Some(*a)));
    }
}

fn over_picture(g: &mut Gfx, t: &Theme, s: &Scene) {
    if let Some((r, dark)) = s.outline {
        outline(g, t, s.at, r, dark);
    }
    if let Some((x, y, h)) = s.caret {
        g.fill(Rect::new(x, y, 2.0, h), 0.0, t.accent());
    }
    if let Some((x, y, r)) = s.ring.filter(|r| r.2 >= 2.0) {
        g.stroke(Rect::new(x - r - 1.0, y - r - 1.0, 2.0 * r + 2.0, 2.0 * r + 2.0), r + 1.0, 1.0, Color(1.0, 1.0, 1.0, 0.8));
        g.stroke(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r, 1.0, Color(0.0, 0.0, 0.0, 0.7));
    }
}

fn button(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, p: Part) {
    let over = s.hover == Some(p);
    let faint = match p {
        Part::Undo => !s.sheet.can_undo(),
        Part::Redo => !s.sheet.can_redo(),
        _ => false,
    };
    match p {
        Part::Color(i) => return dot(g, t, r, COLORS[i], s.color == COLORS[i], over),
        Part::More => {
            // The colour in use; the ring says it is not one of the fixed ones.
            let c = Rect::new(r.x + 4.0, r.y + 6.0, r.w - 8.0, r.h - 12.0);
            g.fill(c, 7.0, Color::hex(s.color));
            g.stroke(c, 7.0, 1.0, t.veil.a(0.3));
            if s.palette.is_some() || over || !COLORS.contains(&s.color) {
                g.stroke(c.inset(-3.0), 10.0, 1.5, if over && s.palette.is_none() { t.accent().a(0.5) } else { t.accent() });
            }
            let ground = Color::hex(s.color);
            let ink = if ground.contrast(Color::hex(0xFFFFFF)) > 3.0 { Color::hex(0xFFFFFF) } else { Color::hex(0x111111) };
            return g.icon('\u{E70D}', c, 90, ink);
        }
        Part::Size => return slider(g, t, s, over),
        Part::Palette | Part::PaletteEdge => return,
        _ => {}
    }
    let chosen = p == Part::Tool(s.tool);
    let main = matches!(p, Part::Save | Part::Apply);
    if main {
        g.fill(r, R_MEDIUM, t.accent().a(if over { 1.0 } else { 0.9 }));
    } else if chosen {
        plate::chosen(g, t, r, R_MEDIUM);
    } else if p == Part::Cancel {
        plate::card(g, t, r, R_MEDIUM);
    }
    if over && !main && !faint {
        g.fill(r, R_MEDIUM, t.hover());
    }
    let ink = if main { t.surface } else if faint { t.dim.a(0.4) } else { t.ink };
    match (p, icon(p)) {
        (Part::Save, Some(c)) => {
            g.icon(c, Rect::new(r.x + 10.0, r.y, 18.0, r.h), 140, ink);
            g.text(i18n::t("editor.view.save"), Rect::new(r.x + 34.0, r.y, r.w - 38.0, r.h), LABEL, ink);
        }
        (_, Some(c)) => g.icon(c, r, 150, ink),
        (Part::Tool(Tool::Line), _) => g.text("╱", r, Font::new(150, 400).align(Align::Center), ink),
        (Part::Fit, _) => g.text(&crate::theme::percent(s.zoom), r, LABEL.align(Align::Center), ink),
        (Part::Apply, _) => g.text(i18n::t("tools.paint.apply"), r, LABEL.align(Align::Center), ink),
        (Part::Cancel, _) => g.text(i18n::t("tools.paint.cancel"), r, LABEL.align(Align::Center), ink),
        _ => {}
    }
}

fn dot(g: &mut Gfx, t: &Theme, r: Rect, color: u32, chosen: bool, over: bool) {
    let c = Rect::new(r.x + (r.w - 17.0) / 2.0, r.y + (r.h - 17.0) / 2.0, 17.0, 17.0);
    g.fill(c, 8.5, Color::hex(color));
    g.stroke(c, 8.5, 1.0, t.veil.a(0.25));
    if chosen || over {
        g.stroke(c.inset(-3.0), 11.5, 1.5, if chosen { t.accent() } else { t.accent().a(0.5) });
    }
}

fn slider(g: &mut Gfx, t: &Theme, s: &Scene, over: bool) {
    let r = track();
    let Some(size) = s.thick else {
        return g.fill(r, 2.0, t.veil.a(0.08));
    };
    g.fill(r, 2.0, t.accent().a(0.3));
    let x = r.x + r.w * part_of(size).min(1.0);
    g.fill(Rect { w: x - r.x, ..r }, 2.0, t.accent());
    let k = if over { 8.0 } else { 7.0 };
    g.fill(Rect::new(x - k, r.y + 2.0 - k, 2.0 * k, 2.0 * k), k, t.accent());
    g.text(&format!("{size:.0} px"), Rect::new(r.x + r.w + 14.0, BAR, 50.0, ROW), SMALL, t.dim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{snapshot, theme};
    use crate::tools::frame::BUTTONS;
    use crate::tools::paint::{brush, letters};

    #[test]
    fn everything_fits_the_smallest_window() {
        for placing in [false, true] {
            let all = parts(LEAST, placing, false, false);
            for (i, (r, p)) in all.iter().enumerate() {
                assert!(r.x >= 0.0 && r.x + r.w <= LEAST.0 && r.y + r.h <= LEAST.1, "{p:?}");
                assert!(r.y >= BAR || r.x + r.w <= LEAST.0 - BUTTONS, "{p:?}");
                let apart = |q: &Rect| r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01;
                for (q, other) in &all[i + 1..] {
                    assert!(apart(q), "{p:?} {other:?}");
                }
            }
        }
        let (d, t) = (crate::tools::parts::dialog(LEAST), table(LEAST));
        assert!(parts(LEAST, false, false, true).iter().all(|(r, _)| r.x >= d.x && r.x + r.w <= d.x + d.w && r.y + r.h <= d.y + d.h));
        assert!(t.w > 700.0 && t.h > 400.0 && palette_card().x >= 0.0);
    }

    /// A small landscape made with the tools themselves.
    fn drawing() -> Sheet {
        let mut s = Sheet::blank(960, 560);
        brush::fill(&mut s, (1.0, 1.0), [0xFB, 0xEE, 0xDC]);
        let mut hill = brush::Stroke::new(&mut s, (0.0, 430.0), 14.0, [0x4A, 0xB2, 0x34], 1.0);
        (1..=48).for_each(|i| hill.to(&mut s, (i as f32 * 20.0, 420.0 - (i as f32 / 7.0).sin() * 50.0)));
        s.finish();
        brush::fill(&mut s, (480.0, 540.0), [0x6E, 0xC9, 0x5A]);
        brush::shape(&mut s, brush::Shape::Ellipse, (720.0, 50.0), (830.0, 160.0), 6.0, [0, 0x8A, 0xFF]);
        s.finish();
        brush::fill(&mut s, (775.0, 105.0), [0, 0xCC, 0xFF]);
        brush::shape(&mut s, brush::Shape::Box, (180.0, 250.0), (380.0, 400.0), 6.0, [0x2B, 0x35, 0xE5]);
        s.finish();
        brush::shape(&mut s, brush::Shape::Arrow, (600.0, 330.0), (400.0, 320.0), 7.0, [0x11; 3]);
        s.finish();
        let mut k = brush::Stroke::new(&mut s, (610.0, 335.0), 40.0, [0, 0xCC, 0xFF], 0.4);
        k.to(&mut s, (790.0, 335.0));
        s.finish();
        let (size, mask) = letters::mask("Bizim ev", 60.0);
        brush::stamp(&mut s, size, &mask, (605.0, 302.0), [0x11; 3]);
        s.finish();
        s
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn paint_screens() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        let (sheet, picture) = (drawing(), palette_picture());
        for dark in [true, false] {
            for name in ["paint", "paint-crop", "paint-palette", "paint-unsaved", "paint-small"] {
                let size = if name == "paint-small" { LEAST } else { (1040.0, 690.0) };
                let t = table(size);
                let k = (t.w / 960.0).min(t.h / 560.0) * 0.95;
                let at = Rect::new(t.x + (t.w - 960.0 * k) / 2.0, t.y + (t.h - 560.0 * k) / 2.0, 960.0 * k, 560.0 * k);
                let crop = name == "paint-crop";
                let scene = Scene {
                    size,
                    sheet: &sheet,
                    changed: None,
                    at,
                    sharp: false,
                    zoom: k,
                    tool: if crop { Tool::Crop } else { Tool::Pen },
                    thick: if crop { None } else { Some(24.0) },
                    color: if name == "paint-palette" { 0x5B2A86 } else { COLORS[3] },
                    hover: match name {
                        "paint-small" => Some(Part::Tool(Tool::Fill)),
                        "paint-unsaved" => Some(Part::Discard),
                        _ => Some(Part::Paste),
                    },
                    note: (name == "paint-palette").then(|| i18n::t("tools.paint.saved")),
                    placing: crop,
                    outline: crop.then(|| (Rect::new(at.x + 160.0, at.y + 190.0, 620.0, 230.0), true)),
                    caret: None,
                    ring: (name == "paint").then_some((at.x + 500.0, at.y + 140.0, 12.0)),
                    palette: (name == "paint-palette").then_some(&*picture),
                    asks: name == "paint-unsaved",
                };
                snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), size.0, size.1, |g| {
                    let t = theme(dark);
                    crate::tools::frame::look(g, &t, size, "Bizim ev.png •", true);
                    draw(g, &t, &scene);
                });
            }
        }
    }

    #[test]
    fn the_palette_has_every_kind_of_colour() {
        assert_eq!([(0.0, 0.5), (0.3, 0.5), (0.6, 0.5), (0.5, 0.0), (0.5, 1.0), (1.0, 0.0), (1.0, 1.0)].map(|(x, y)| palette_color(x, y)), [0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF, 0, 0xFFFFFF, 0]);
    }

    #[test]
    fn the_slider_reaches_every_thickness_it_shows() {
        assert_eq!((size_at(0.0), size_at(1.0)), SIZES);
        for size in [1.0, 5.0, 36.0, 120.0] {
            assert_eq!(size_at(part_of(size)), size);
        }
    }
}
