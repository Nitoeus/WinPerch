//! The look section of settings: themes as small pictures, accent colours, transparency and sizes.

use super::settings::layout::{BODY, GAP as BETWEEN, SIDE, TITLE_H};
use super::*;
use crate::size;

const X: f32 = BODY.x + SIDE;
const W: f32 = BODY.w - 2.0 * SIDE;

/// Cards of the themes, the accents and the sliders.
const THEMES: Rect = Rect::new(BODY.x, BODY.y + TITLE_H, BODY.w, 126.0);
const COLOURS: Rect = Rect::new(BODY.x, THEMES.y + THEMES.h + BETWEEN + TITLE_H, BODY.w, 44.0);
const SIZES: Rect = Rect::new(BODY.x, COLOURS.y + COLOURS.h + BETWEEN, BODY.w, BODY.y + BODY.h - COLOURS.y - COLOURS.h - BETWEEN);

const THEMES_Y: f32 = THEMES.y + 11.0;
const COLUMNS: usize = 4;
const GAP: f32 = 10.0;
const CARD_H: f32 = 37.0;
/// From one row of themes to the next; the name stands below the picture.
const THEME_ROW: f32 = 56.0;

const SLIDER_ROW: f32 = (SIZES.h - 6.0) / 2.0;
const SLIDER_W: f32 = (W - 24.0) / 2.0;

/// The two that follow something come first, then the colours as in a rainbow. Settings keep the number, not the place.
const ACCENTS: [usize; size::ACCENT_COUNT] = [size::FROM_WINDOWS, size::FROM_PICTURE, 4, 5, 6, 0, 1, 2, 3, 7];
const SLIDERS: [usize; size::COUNT] = [size::GLASS, size::PERCH, size::DOCK, size::ICON];

fn theme_card(i: usize) -> Rect {
    const CARD_W: f32 = (W - (COLUMNS as f32 - 1.0) * GAP) / COLUMNS as f32;
    Rect::new(X + (i % COLUMNS) as f32 * (CARD_W + GAP), THEMES_Y + (i / COLUMNS) as f32 * THEME_ROW, CARD_W, CARD_H)
}

/// `at`: place in `ACCENTS`.
fn swatch(at: usize) -> Rect {
    let step = W / ACCENTS.len() as f32;
    Rect::new(X + at as f32 * step, COLOURS.y + 6.0, step, 32.0)
}

fn slider_cell(at: usize) -> Rect {
    Rect::new(X + (at % 2) as f32 * (SLIDER_W + 24.0), SIZES.y + 1.0 + (at / 2) as f32 * SLIDER_ROW, SLIDER_W, SLIDER_ROW)
}

/// The line of the slider; the knob at either end stays inside the cell.
pub fn bar(i: usize) -> Rect {
    let c = slider_cell(SLIDERS.iter().position(|n| *n == i).unwrap_or(0));
    Rect::new(c.x + 7.0, c.y + 27.0, c.w - 14.0, 20.0)
}

/// Dock sizes mean nothing while the dock is off.
fn works(s: &Scene, i: usize) -> bool {
    s.dock || !matches!(i, size::DOCK | size::ICON)
}

pub fn zones(s: &Scene, z: &mut Vec<(Rect, Act)>) {
    z.extend((0..size::GROUND_COUNT).map(|i| {
        let c = theme_card(i);
        (Rect::new(c.x, c.y, c.w, THEME_ROW - 4.0), Act::Ground(i))
    }));
    z.extend(ACCENTS.into_iter().enumerate().map(|(at, i)| (swatch(at), Act::Accent(i))));
    z.extend(SLIDERS.into_iter().filter(|i| works(s, *i)).map(|i| (grip(bar(i)), Act::Size(i))));
}

pub fn draw(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    g.text(i18n::t("perch.pages.settings.theme"), above(THEMES), CAPTION, t.dim);
    [THEMES, COLOURS, SIZES].into_iter().for_each(|r| card(g, t, r, R_LARGE));
    for i in 0..size::GROUND_COUNT {
        theme(g, s, t, i);
    }
    accents(g, s, t);
    for (at, i) in SLIDERS.into_iter().enumerate() {
        size_row(g, s, t, slider_cell(at), i);
    }
}

/// Line of the name above a card.
fn above(r: Rect) -> Rect {
    Rect::new(r.x + 2.0, r.y - TITLE_H, r.w - 4.0, TITLE_H)
}

/// A tiny perch and dock in the theme's own colours.
fn theme(g: &mut Gfx, s: &Scene, t: &Theme, i: usize) {
    let (r, picked) = (theme_card(i), size::ground() == i);
    let back = size::surface(i, t.light);
    let front = size::accent_on(size::match_of(i), back, t.light);
    g.fill(r, R_MEDIUM, back);
    if picked || s.hover == Some(Act::Ground(i)) {
        g.stroke(r.inset(-3.0), R_MEDIUM + 3.0, 2.0, if picked { s.accent() } else { s.accent().a(0.5) });
    }
    let sign = Rect::new(r.x + 9.0, r.y + 7.0, 13.0, 13.0);
    match i {
        size::LIKE_WINDOWS => windows_sign(g, sign, front),
        i if i + 1 == size::GROUND_COUNT => g.icon(PICTURE, sign, 110, front),
        _ => g.fill(sign, 6.5, front),
    }
    g.fill(Rect::new(sign.x + 19.0, r.y + 9.0, 32.0, 3.5), 1.7, t.ink.a(0.75));
    g.fill(Rect::new(sign.x + 19.0, r.y + 15.5, 20.0, 3.0), 1.5, t.ink.a(0.35));
    let dock = Rect::new(r.x + 9.0, r.y + r.h - 12.0, r.w - 18.0, 6.0);
    g.fill(dock, 3.0, t.ink.a(0.12));
    g.fill(Rect::new(dock.x, dock.y, dock.w * 0.45, dock.h), 3.0, front);
    let name = Rect::new(r.x - 4.0, r.y + r.h + 3.0, r.w + 8.0, 14.0);
    g.text(size::ground_name(i, t.light), name, Font::new(100, if picked { 600 } else { 400 }).align(Align::Center), if picked { t.ink } else { t.dim });
}

fn accents(g: &mut Gfx, s: &Scene, t: &Theme) {
    let title = i18n::t("perch.pages.settings.accent");
    let line = above(COLOURS);
    g.text(title, line, CAPTION, t.dim);
    // The name of the one pointed at, otherwise of the chosen one.
    let named = if let Some(Act::Accent(i)) = s.hover { i } else { size::accent() };
    g.text(size::accent_name(named), line, SMALL.align(Align::Right), t.dim);
    for (at, i) in ACCENTS.into_iter().enumerate() {
        let (c, picked) = (swatch(at), size::accent() == i);
        let color = size::accent_on(i, t.surface, t.light);
        g.fill(around(c, 22.0), 11.0, color);
        if picked || s.hover == Some(Act::Accent(i)) {
            g.stroke(around(c, 29.0), 14.5, 2.0, if picked { color } else { color.a(0.5) });
        }
        match i {
            size::FROM_WINDOWS => windows_sign(g, around(c, 9.0), t.surface),
            size::FROM_PICTURE => g.icon(PICTURE, c, 105, t.surface),
            _ if picked => g.icon('\u{E73E}', c, 105, t.surface),
            _ => {}
        }
    }
}

fn windows_sign(g: &Gfx, r: Rect, c: Color) {
    let side = (r.w - 1.0) / 2.0;
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        g.fill(Rect::new(r.x + x * (side + 1.0), r.y + y * (side + 1.0), side, side), 0.7, c);
    }
}

fn size_row(g: &mut Gfx, s: &Scene, t: &Theme, r: Rect, i: usize) {
    let on = works(s, i);
    let line = Rect::new(r.x, r.y + 7.0, r.w, 18.0);
    let value = size::percent(i);
    let faint = |c: Color| if on { c } else { c.a(0.4) };
    g.text(size::name(i), line, SMALL, faint(t.ink));
    g.text(&percent(value as f32 / 100.0), line, SMALL.align(Align::Right), faint(t.dim));
    if on {
        slider(g, s, bar(i), size::part(i, value));
    } else {
        let b = bar(i);
        g.fill(Rect::new(b.x, b.y + b.h / 2.0 - 2.0, b.w, 4.0), 2.0, t.veil.a(0.10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accent_is_offered_once() {
        let mut all = ACCENTS.to_vec();
        all.sort();
        assert_eq!(all, (0..size::ACCENT_COUNT).collect::<Vec<_>>());
    }
}
