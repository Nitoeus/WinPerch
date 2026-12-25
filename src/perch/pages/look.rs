//! The look section of settings: themes as small pictures, accent colours, transparency and sizes.

use super::settings::layout::{BODY, GAP as BETWEEN, LINE_H, SIDE, TITLE_H, seen};
use super::*;
use crate::size::{self, Dye};

const X: f32 = BODY.x + SIDE;
const W: f32 = BODY.w - 2.0 * SIDE;

/// Cards of the themes, the accents and the sliders, before scrolling.
const THEMES: Rect = Rect::new(BODY.x, BODY.y + TITLE_H, BODY.w, 220.0);
const COLOURS: Rect = Rect::new(BODY.x, THEMES.y + THEMES.h + BETWEEN + TITLE_H, BODY.w, 44.0);
const SIZES: Rect = Rect::new(BODY.x, COLOURS.y + COLOURS.h + BETWEEN, BODY.w, 106.0);
/// All of it.
pub const HIGH: f32 = SIZES.y + SIZES.h - BODY.y;

const COLUMNS: usize = 3;
const GAP: f32 = 10.0;
const CARD_W: f32 = (W - (COLUMNS as f32 - 1.0) * GAP) / COLUMNS as f32;
const CARD_H: f32 = 46.0;
/// From one row of themes to the next; the name stands below the picture.
const THEME_ROW: f32 = 70.0;

const SLIDER_ROW: f32 = (SIZES.h - 6.0) / 2.0;
const SLIDER_W: f32 = (W - 24.0) / 2.0;

/// The two that follow something come first, then the colours as in a rainbow and the user's own. Settings keep the
/// number, not the place.
const ACCENTS: [usize; size::ACCENT_COUNT] = [size::FROM_WINDOWS, size::FROM_PICTURE, 4, 5, 6, 0, 1, 2, 3, 7, size::OWN_ACCENT];
const SLIDERS: [usize; size::COUNT] = [size::GLASS, size::PERCH, size::DOCK, size::ICON];

const PLUS: char = '\u{E710}';
const PEN: char = '\u{E70F}';
const TICK: char = '\u{E73E}';

/// How much is above the view; while drawing, on its way there.
fn gone(s: &Scene) -> f32 {
    glide::to("gone", (s.top as f32 * LINE_H).min(HIGH - BODY.h).max(0.0), glide::SCROLL).max(0.0)
}

fn up(r: Rect, gone: f32) -> Rect {
    Rect { y: r.y - gone, ..r }
}

fn theme_card(i: usize) -> Rect {
    Rect::new(X + (i % COLUMNS) as f32 * (CARD_W + GAP), THEMES.y + 12.0 + (i / COLUMNS) as f32 * THEME_ROW, CARD_W, CARD_H)
}

/// `at`: place in `ACCENTS`.
fn swatch(at: usize) -> Rect {
    let step = W / ACCENTS.len() as f32;
    Rect::new(X + at as f32 * step, COLOURS.y + 6.0, step, 32.0)
}

fn slider_cell(at: usize) -> Rect {
    Rect::new(X + (at % 2) as f32 * (SLIDER_W + 24.0), SIZES.y + 1.0 + (at / 2) as f32 * SLIDER_ROW, SLIDER_W, SLIDER_ROW)
}

/// The line of the slider; the knob at either end stays inside the cell. Scrolling does not change its place sideways.
pub fn bar(i: usize) -> Rect {
    let c = slider_cell(SLIDERS.iter().position(|n| *n == i).unwrap_or(0));
    Rect::new(c.x + 7.0, c.y + 27.0, c.w - 14.0, 20.0)
}

/// Dock sizes mean nothing while the dock is off.
fn works(s: &Scene, i: usize) -> bool {
    s.dock || !matches!(i, size::DOCK | size::ICON)
}

pub fn zones(s: &Scene, z: &mut Vec<(Rect, Act)>) {
    let themes = (0..size::GROUND_COUNT).map(|i| (Rect { h: THEME_ROW - 4.0, ..theme_card(i) }, Act::Ground(i)));
    let accents = ACCENTS.into_iter().enumerate().map(|(at, i)| (swatch(at), Act::Accent(i)));
    let sliders = SLIDERS.into_iter().filter(|i| works(s, *i)).map(|i| (grip(bar(i)), Act::Size(i)));
    let gone = gone(s);
    z.extend(themes.chain(accents).chain(sliders).filter_map(|(r, act)| Some((seen(up(r, gone), BODY)?, act))));
}

pub fn draw(g: &mut Gfx, s: &Scene) {
    let (t, gone) = (&s.theme(), gone(s));
    // Wider than the cards: their shadow is not cut. What goes on beyond the edge fades.
    g.push_soft(Rect::new(BODY.x - 4.0, BODY.y - 2.0, BODY.w + 8.0, BODY.h + 4.0), gone.clamp(0.0, 14.0), (HIGH - BODY.h - gone).clamp(0.0, 20.0));
    g.text(i18n::t("perch.pages.settings.theme"), above(up(THEMES, gone)), CAPTION, t.dim);
    [THEMES, COLOURS, SIZES].into_iter().for_each(|r| card(g, t, up(r, gone), R_LARGE));
    for i in 0..size::GROUND_COUNT {
        theme(g, s, t, up(theme_card(i), gone), i);
    }
    accents(g, s, t, gone);
    for (at, i) in SLIDERS.into_iter().enumerate() {
        size_row(g, s, t, gone, slider_cell(at), i);
    }
    g.pop_clip();
    let k = BODY.h / HIGH;
    g.fill(Rect::new(BODY.x + BODY.w + 4.0, BODY.y + gone * k, 3.0, BODY.h * k), 1.5, t.veil.a(0.25));
}

/// Line of the name above a card.
fn above(r: Rect) -> Rect {
    Rect::new(r.x + 2.0, r.y - TITLE_H, r.w - 4.0, TITLE_H)
}

/// A tiny window and dock in the theme's own colours.
fn theme(g: &mut Gfx, s: &Scene, t: &Theme, place: Rect, i: usize) {
    let (picked, over) = (size::ground() == i, s.hover == Some(Act::Ground(i)));
    let near = glide::on(("theme", i), over, if over { glide::HOVER_IN } else { glide::HOVER_OUT });
    let r = place.inset(-1.5 * near);
    let back = size::surface(i, t.light);
    let front = size::accent_on(size::match_of(i), back, t.light);
    let new = i == size::OWN_GROUND && Dye::Ground.picked().is_none();
    // A soft shadow keeps a white theme apart from a white card.
    for (d, dark) in [(2.0, 0.03), (1.0, 0.05)] {
        g.fill(Rect { y: r.y - d + 1.0, ..r.inset(-d) }, R_MEDIUM + d, Color::hex(0x000000).a(dark));
    }
    g.fill(r, R_MEDIUM, back);
    if picked {
        g.stroke(r.inset(-4.0), R_MEDIUM + 4.0, 2.0, s.accent());
    }
    let sign = Rect::new(r.x + 10.0, r.y + 9.0, 13.0, 13.0);
    match i {
        size::LIKE_WINDOWS => windows_sign(g, sign, front),
        size::PICTURE => g.icon(PICTURE, sign, 110, front),
        size::OWN_GROUND => g.icon(if new { PLUS } else { PEN }, sign, 110, front),
        _ => g.fill(sign, 6.5, front),
    }
    g.fill(Rect::new(sign.x + 20.0, r.y + 11.0, 36.0, 3.5), 1.7, t.ink.a(0.75));
    g.fill(Rect::new(sign.x + 20.0, r.y + 17.5, 22.0, 3.0), 1.5, t.ink.a(0.35));
    let dock = Rect::new(r.x + r.w * 0.2, r.y + r.h - 14.0, r.w * 0.6, 9.0);
    g.fill(dock, 4.0, t.ink.a(0.12));
    for n in 0..5 {
        let at = Rect::new(dock.x + dock.w / 2.0 - 25.0 + n as f32 * 11.0, dock.y + 2.0, 5.0, 5.0);
        g.fill(at, 1.5, if n == 0 { front } else { t.ink.a(0.35) });
    }
    if picked {
        let mark = Rect::new(r.x + r.w - 23.0, r.y + 7.0, 16.0, 16.0);
        g.fill(mark, 8.0, front);
        g.icon(TICK, mark, 85, back);
    }
    let name = Rect::new(place.x, place.y + place.h + 4.0, place.w, 15.0);
    g.text(size::ground_name(i, t.light), name, Font::new(110, if picked { 600 } else { 400 }).align(Align::Center), if picked || over { t.ink } else { t.dim });
}

fn accents(g: &mut Gfx, s: &Scene, t: &Theme, gone: f32) {
    let line = above(up(COLOURS, gone));
    g.text(i18n::t("perch.pages.settings.accent"), line, CAPTION, t.dim);
    // The name of the one pointed at, otherwise of the chosen one.
    let named = if let Some(Act::Accent(i)) = s.hover { i } else { size::accent() };
    g.text(size::accent_name(named), line, SMALL.align(Align::Right), t.dim);
    for (at, i) in ACCENTS.into_iter().enumerate() {
        let (c, picked) = (up(swatch(at), gone), size::accent() == i);
        let color = size::accent_on(i, t.surface, t.light);
        let near = glide::on(("accent", i), s.hover == Some(Act::Accent(i)), glide::HOVER_IN);
        let dot = around(c, 22.0 + 2.5 * near);
        if picked {
            g.stroke(around(c, 30.0), 15.0, 2.0, color);
        }
        if i == size::OWN_ACCENT && Dye::Accent.picked().is_none() {
            g.fill(dot, dot.w / 2.0, t.veil.a(0.12));
            g.icon(PLUS, c, 105, t.ink);
            continue;
        }
        g.fill(dot, dot.w / 2.0, color);
        match i {
            size::FROM_WINDOWS => windows_sign(g, around(c, 9.0), t.surface),
            size::FROM_PICTURE => g.icon(PICTURE, c, 105, t.surface),
            size::OWN_ACCENT => g.icon(PEN, c, 105, t.surface),
            _ if picked => g.icon(TICK, c, 105, t.surface),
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

fn size_row(g: &mut Gfx, s: &Scene, t: &Theme, gone: f32, cell: Rect, i: usize) {
    let (on, r, b) = (works(s, i), up(cell, gone), up(bar(i), gone));
    let line = Rect::new(r.x, r.y + 7.0, r.w, 18.0);
    let value = size::percent(i);
    let faint = |c: Color| if on { c } else { c.a(0.4) };
    g.text(size::name(i), line, SMALL, faint(t.ink));
    g.text(&percent(value as f32 / 100.0), line, SMALL.align(Align::Right), faint(t.dim));
    if on {
        slider(g, s, b, size::part(i, value));
    } else {
        g.fill(Rect::new(b.x, b.y + b.h / 2.0 - 2.0, b.w, 4.0), 2.0, t.veil.a(0.10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perch::view::tests::scene;

    #[test]
    fn every_accent_is_offered_once() {
        let mut all = ACCENTS.to_vec();
        all.sort();
        assert_eq!(all, (0..size::ACCENT_COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn everything_can_be_reached_by_scrolling() {
        let mut s = scene(View::Settings);
        let at = |s: &Scene| {
            let mut z = Vec::new();
            zones(s, &mut z);
            z.into_iter().map(|z| z.1).collect::<Vec<_>>()
        };
        let first = at(&s);
        s.top = 99;
        let last = at(&s);
        let has = |all: &[Act], a| all.contains(&a);
        assert!((0..size::GROUND_COUNT).all(|i| has(&first, Act::Ground(i))) && (0..size::ACCENT_COUNT).all(|i| has(&first, Act::Accent(i))));
        assert!((0..size::COUNT).all(|i| has(&last, Act::Size(i))));
        assert!(THEMES.y + THEMES.h >= theme_card(size::GROUND_COUNT - 1).y + THEME_ROW - 4.0);
    }
}
