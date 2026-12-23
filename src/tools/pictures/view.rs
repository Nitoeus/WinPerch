//! Look of the picture viewer: sizes, clickable places, drawing. Does not change state.

use crate::gfx::{Align, Font, Gfx, Rect};
use crate::i18n;
use crate::measure::{BODY, HEADING, R_MEDIUM, R_SMALL, SMALL};
use crate::plate;
use crate::theme::Theme;
use crate::tools::frame::BAR;
use crate::tools::parts::{LABEL, answers, outline, pill, question};

const PAD: f32 = 10.0;
/// Row under the picture.
const FOOT: f32 = 44.0;
const SIDE: f32 = 34.0;
const ARROW: f32 = 44.0;
pub const LEAST: (f32, f32) = (680.0, 460.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Open,
    Left,
    Right,
    Crop,
    Copy,
    Paint,
    Save,
    Before,
    Next,
    Smaller,
    Larger,
    /// Whole picture or its real size.
    Fit,
    /// Cuts to the chosen area, or gives it up.
    Apply,
    Cancel,
    SaveFirst,
    Discard,
    Stay,
}

const ANSWERS: [Part; 3] = [Part::SaveFirst, Part::Discard, Part::Stay];

/// What stands on the table.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shown {
    /// Nothing was opened yet.
    Nothing,
    Reading,
    Failed,
    Picture,
}

pub struct Scene<'a> {
    pub size: (f32, f32),
    pub shown: Shown,
    /// Id, size and pixels.
    pub picture: Option<(u64, (u32, u32), &'a [u8])>,
    pub at: Rect,
    pub zoom: f32,
    /// Place in the folder, from 1, and how many there are.
    pub count: (usize, usize),
    pub hover: Option<Part>,
    pub edited: bool,
    pub cropping: bool,
    /// Area to keep, in the window.
    pub outline: Option<Rect>,
    pub note: Option<&'a str>,
    pub asks: bool,
}

/// Where the picture is seen.
pub fn table(size: (f32, f32)) -> Rect {
    Rect::new(PAD, BAR, size.0 - 2.0 * PAD, size.1 - BAR - FOOT)
}

pub fn parts(size: (f32, f32), shown: Shown, many: bool, cropping: bool, asks: bool) -> Vec<(Rect, Part)> {
    if asks {
        return answers(size).into_iter().zip(ANSWERS).collect();
    }
    let mut all = Vec::new();
    let t = table(size);
    if shown == Shown::Nothing {
        all.push((Rect::new(t.x + t.w / 2.0 - 80.0, t.y + t.h / 2.0 + 26.0, 160.0, 38.0), Part::Open));
        return all;
    }
    let y = (BAR - SIDE) / 2.0;
    let mut x = 186.0;
    for (part, w, gap) in [(Part::Open, SIDE, 14.0), (Part::Left, SIDE, 2.0), (Part::Right, SIDE, 2.0), (Part::Crop, SIDE, 14.0), (Part::Copy, SIDE, 2.0), (Part::Paint, SIDE, 8.0), (Part::Save, 98.0, 0.0)] {
        if shown == Shown::Picture || part == Part::Open {
            all.push((Rect::new(x, y, w, SIDE), part));
        }
        x += w + gap;
    }
    let (y, right) = (size.1 - FOOT + (FOOT - SIDE) / 2.0, size.0 - PAD);
    if cropping {
        all.extend([(Rect::new(right - 92.0, y, 92.0, SIDE), Part::Cancel), (Rect::new(right - 190.0, y, 92.0, SIDE), Part::Apply)]);
        return all;
    }
    if many {
        let y = t.y + (t.h - ARROW) / 2.0;
        all.extend([(Rect::new(t.x + 12.0, y, ARROW, ARROW), Part::Before), (Rect::new(t.x + t.w - 12.0 - ARROW, y, ARROW, ARROW), Part::Next)]);
    }
    if shown == Shown::Picture {
        all.extend([(Rect::new(right - SIDE, y, SIDE, SIDE), Part::Larger), (Rect::new(right - SIDE - 58.0, y, 58.0, SIDE), Part::Fit), (Rect::new(right - 2.0 * SIDE - 58.0, y, SIDE, SIDE), Part::Smaller)]);
    }
    all
}

fn icon(p: Part) -> Option<char> {
    Some(match p {
        Part::Open => '\u{E838}',
        Part::Left | Part::Right => '\u{E7AD}',
        Part::Crop => '\u{E7A8}',
        Part::Copy => '\u{E8C8}',
        Part::Paint => '\u{E771}',
        Part::Save => '\u{E74E}',
        Part::Before => '\u{E76B}',
        Part::Next => '\u{E76C}',
        Part::Smaller => '\u{E71F}',
        Part::Larger => '\u{E8A3}',
        _ => return None,
    })
}

/// Its name, shown under the cursor.
fn name(p: Part) -> Option<(&'static str, &'static str)> {
    Some(match p {
        Part::Open => (i18n::t("tools.paint.open"), "Ctrl+O"),
        Part::Left => (i18n::t("tools.pictures.left"), "L"),
        Part::Right => (i18n::t("tools.pictures.right"), "R"),
        Part::Crop => (i18n::t("tools.paint.crop"), "C"),
        Part::Copy => (i18n::t("tools.paint.copy"), "Ctrl+C"),
        Part::Paint => (i18n::t("tools.pictures.paint"), "P"),
        Part::Save => (i18n::t("editor.view.save"), "Ctrl+S"),
        Part::Smaller => (i18n::t("tools.paint.zoom_out"), "-"),
        Part::Larger => (i18n::t("tools.paint.zoom_in"), "+"),
        Part::Fit => (i18n::t("tools.paint.fit"), "0"),
        _ => return None,
    })
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    let table = table(s.size);
    let all = parts(s.size, s.shown, s.count.1 > 1, s.cropping, false);
    g.fill(table, R_SMALL, t.veil.a(if t.light { 0.07 } else { 0.05 }));
    match (s.shown, s.picture) {
        (Shown::Nothing, _) => {
            g.icon('\u{E91B}', Rect::new(table.x, table.y + table.h / 2.0 - 78.0, table.w, 48.0), 380, t.dim);
            g.text(i18n::t("tools.pictures.nothing"), Rect::new(table.x, table.y + table.h / 2.0 - 20.0, table.w, 26.0), HEADING.align(Align::Center), t.ink);
        }
        (Shown::Failed, _) => g.text(i18n::t("files.ocr.couldnt_open_the_picture"), table, BODY.align(Align::Center), t.dim),
        // The one before stays until the next is ready.
        (_, Some((id, side, px))) => {
            g.push_clip(table, R_SMALL);
            g.canvas(id, side, px, None, s.at, s.zoom >= 3.0);
            if let Some(r) = s.outline {
                outline(g, t, s.at, r, true);
            }
            g.pop_clip();
        }
        _ => {}
    }
    for (r, p) in &all {
        button(g, t, s, *r, *p);
    }
    let foot = Rect::new(PAD + 6.0, s.size.1 - FOOT, s.size.0 - 240.0, FOOT);
    if s.cropping {
        g.text(i18n::t("tools.pictures.choose"), foot, SMALL, t.dim);
    } else if s.count.1 > 0 {
        let side = s.picture.filter(|_| s.shown == Shown::Picture).map(|p| format!("  ·  {} × {}", p.1.0, p.1.1)).unwrap_or_default();
        g.text(&format!("{} / {}{side}", s.count.0, s.count.1), foot, SMALL, t.dim);
    }
    if let Some(note) = s.note {
        pill(g, t, note, (table.x + table.w / 2.0, table.y + table.h - 46.0), table, LABEL);
    } else if let Some((r, p)) = all.iter().find(|(_, p)| s.hover == Some(*p) && s.shown != Shown::Nothing && !s.asks)
        && let Some((name, keys)) = name(*p)
    {
        // Under the title bar, above the row at the bottom.
        let y = if r.y < BAR { r.y + r.h + 5.0 } else { r.y - 32.0 };
        pill(g, t, &format!("{name} · {keys}"), (r.x + r.w / 2.0, y), Rect::new(4.0, 0.0, s.size.0 - 8.0, s.size.1), SMALL);
    }
    if s.asks {
        question(g, t, s.size, ANSWERS.iter().position(|a| s.hover == Some(*a)));
    }
}

fn button(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, p: Part) {
    let over = s.hover == Some(p);
    if matches!(p, Part::Before | Part::Next) {
        // Over the picture: needs a ground of its own.
        let round = r.w / 2.0;
        g.fill(r, round, t.surface.a(if over { 0.95 } else { 0.6 }));
        return g.icon(icon(p).unwrap_or(' '), r, 160, t.ink);
    }
    let faint = p == Part::Save && !s.edited;
    let main = matches!(p, Part::Apply) || p == Part::Save && s.edited || p == Part::Open && s.shown == Shown::Nothing;
    if main {
        g.fill(r, R_MEDIUM, t.accent().a(if over { 1.0 } else { 0.9 }));
    } else if p == Part::Crop && s.cropping {
        g.fill(r, R_MEDIUM, t.accent().a(0.22));
        g.stroke(r, R_MEDIUM, 1.0, t.accent().a(0.55));
    } else if p == Part::Cancel {
        plate::card(g, t, r, R_MEDIUM);
    }
    if over && !main && !faint {
        g.fill(r, R_MEDIUM, t.hover());
    }
    let ink = if main { t.surface } else if faint { t.dim.a(0.4) } else { t.ink };
    let middle: Font = LABEL.align(Align::Center);
    match (p, icon(p)) {
        (Part::Save, Some(c)) => {
            g.icon(c, Rect::new(r.x + 10.0, r.y, 18.0, r.h), 140, ink);
            g.text(i18n::t("editor.view.save"), Rect::new(r.x + 34.0, r.y, r.w - 38.0, r.h), LABEL, ink);
        }
        (Part::Open, _) if s.shown == Shown::Nothing => g.text(i18n::t("tools.pictures.open"), r, middle, ink),
        // The same arrow, seen in a mirror.
        (Part::Left, Some(c)) => g.mirrored(r, |g| g.icon(c, r, 150, ink)),
        (_, Some(c)) => g.icon(c, r, 150, ink),
        (Part::Fit, _) => g.text(&crate::theme::percent(s.zoom), r, middle, ink),
        (Part::Apply, _) => g.text(i18n::t("tools.paint.crop"), r, middle, ink),
        (Part::Cancel, _) => g.text(i18n::t("tools.paint.cancel"), r, middle, ink),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{snapshot, theme};
    use crate::tools::frame::{self, BUTTONS};

    #[test]
    fn everything_fits_the_smallest_window() {
        for cropping in [false, true] {
            let all = parts(LEAST, Shown::Picture, true, cropping, false);
            for (i, (r, p)) in all.iter().enumerate() {
                assert!(r.x >= 0.0 && r.x + r.w <= LEAST.0 && r.y + r.h <= LEAST.1, "{p:?}");
                assert!(r.y >= BAR || r.x + r.w <= LEAST.0 - BUTTONS, "{p:?}");
                for (q, other) in &all[i + 1..] {
                    assert!(r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01, "{p:?} {other:?}");
                }
            }
        }
    }

    /// A made-up landscape.
    fn landscape(w: u32, h: u32) -> Vec<u8> {
        let hill = |x: f32, at: f32, tall: f32, k: f32| at - tall * (x * k).sin();
        (0..w * h)
            .flat_map(|i| {
                let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
                let sun = (x - 0.72).hypot((y - 0.3) * h as f32 / w as f32) < 0.06;
                let c: [f32; 3] = if y > hill(x, 0.86, 0.06, 7.0) {
                    [58.0, 92.0, 48.0]
                } else if y > hill(x, 0.68, 0.1, 4.6) {
                    [122.0, 128.0, 74.0]
                } else if sun {
                    [150.0, 226.0, 255.0]
                } else {
                    [236.0 - 120.0 * y, 176.0 + 20.0 * y, 120.0 + 150.0 * y]
                };
                [c[0] as u8, c[1] as u8, c[2] as u8, 255]
            })
            .collect()
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn pictures_screens() {
        let px = landscape(1200, 800);
        let size = (900.0, 640.0);
        let t = table(size);
        let at = Rect::new(t.x + (t.w - 804.0) / 2.0, t.y + 8.0, 804.0, 536.0);
        for dark in [false, true] {
            let theme = theme(dark);
            for (name, shown, cropping, asks) in [("picture", Shown::Picture, false, false), ("crop", Shown::Picture, true, false), ("empty", Shown::Nothing, false, false), ("ask", Shown::Picture, false, true)] {
                let s = Scene {
                    size,
                    shown,
                    picture: Some((9_000_001, (1200, 800), &px)),
                    at,
                    zoom: 0.67,
                    count: if shown == Shown::Nothing { (0, 0) } else { (3, 48) },
                    hover: (!cropping).then_some(if asks { Part::Stay } else { Part::Paint }),
                    edited: cropping || asks,
                    cropping,
                    outline: cropping.then_some(Rect::new(at.x + 180.0, at.y + 90.0, 420.0, 320.0)),
                    note: None,
                    asks,
                };
                let title = if shown == Shown::Nothing { crate::own::Own::Pictures.name() } else { "Kapadokya 03.jpg" };
                snapshot(&format!("pictures-{name}-{}", if dark { "dark" } else { "light" }), size.0, size.1, |g| {
                    frame::look(g, &theme, size, title, true);
                    draw(g, &theme, &s);
                });
            }
        }
    }
}
