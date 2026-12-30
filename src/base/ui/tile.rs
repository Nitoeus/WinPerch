//! Buttons and sliders of quick settings, the same on the perch and on the dock.

use crate::flow::blend;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::glide::{self, CROSS, spot};
use crate::i18n;
use crate::measure::{NAME, R_LARGE, R_MEDIUM, SMALL, STRONG};
use crate::plate;
use crate::theme::{Theme, percent};

pub const TILE_H: f32 = 56.0;
pub const BAR_H: f32 = 52.0;
/// Space between tiles.
pub const GAP: f32 = 8.0;

/// Arrow to more of the same, and the sign of what opens outside.
pub const MORE: char = '\u{E76C}';
pub const OUTSIDE: char = '\u{E8A7}';

/// Side of the round place of the icon.
const ROUND: f32 = 34.0;
const TEXT_X: f32 = 54.0;
/// Room of the sign at the right end: what the text leaves to it, and where it can be pressed.
const END_W: f32 = 28.0;
const END_REACH: f32 = 36.0;

/// A button that says what it is, and below that how it is now.
pub struct Tile<'a> {
    pub icon: char,
    pub name: &'a str,
    pub state: &'a str,
    /// None for what opens something and is neither on nor off.
    pub on: Option<bool>,
    /// False for what this computer lacks.
    pub there: bool,
    /// `MORE` or `OUTSIDE`.
    pub end: Option<char>,
}

/// How a switch says it: on, off, or not on this computer.
pub fn state(on: Option<bool>) -> &'static str {
    match on {
        Some(true) => i18n::t("common.on"),
        Some(false) => i18n::t("common.off"),
        None => i18n::t("common.missing"),
    }
}

/// Place of the sign at the right end of a tile, for one that is a button of its own.
pub fn end(r: Rect) -> Rect {
    Rect::new(r.x + r.w - END_REACH, r.y, END_REACH, r.h)
}

/// `over`: is the mouse over the tile, over its right end?
pub fn tile(g: &mut Gfx, t: &Theme, r: Rect, k: &Tile, over: (bool, bool)) {
    let on = glide::on(("tile", spot(r)), k.on == Some(true), CROSS);
    if on < 1.0 {
        plate::card(g, t, r, R_LARGE);
    }
    if on > 0.0 {
        g.fill(r, R_LARGE, plate::tint(t).a(on));
    }
    plate::hover(g, t, r, R_LARGE, over.0);
    let faint = |c: Color| if k.there { c } else { c.a(0.45) };
    let round = Rect::new(r.x + 11.0, r.y + (r.h - ROUND) / 2.0, ROUND, ROUND);
    if k.on.is_some() || !k.there {
        g.fill(round, ROUND / 2.0, blend(faint(t.veil.a(0.10)), t.accent(), on));
    }
    g.icon(k.icon, round, 160, blend(faint(t.ink), t.surface, on));
    let text = Rect::new(r.x + TEXT_X, r.y, r.w - TEXT_X - if k.end.is_some() { END_W } else { 8.0 }, r.h);
    let mid = r.y + r.h / 2.0;
    g.text(k.name, Rect { y: mid - 18.0, h: 19.0, ..text }, STRONG, faint(t.ink));
    g.text(k.state, Rect { y: mid + 1.0, h: 16.0, ..text }, SMALL, faint(t.dim));
    if let Some(sign) = k.end {
        let at = end(r);
        plate::hover(g, t, at.inset(4.0), R_MEDIUM, over.1);
        g.icon(sign, at, if sign == MORE { 100 } else { 120 }, faint(t.dim));
    }
}

/// A card with a slider: its sign at the left, the line, the percentage.
pub struct Bar<'a> {
    pub icon: char,
    /// 0..1
    pub value: Option<f32>,
    /// Told when there is no value.
    pub none: &'a str,
    /// Its sign can be pressed.
    pub button: bool,
    /// An arrow at the end leads to more.
    pub more: bool,
}

pub const fn sign(r: Rect) -> Rect {
    Rect::new(r.x + 8.0, r.y + (r.h - 32.0) / 2.0, 32.0, 32.0)
}

/// Where the line stands in the card `r`.
pub const fn line(r: Rect, more: bool) -> Rect {
    Rect::new(r.x + 48.0, r.y + (r.h - 20.0) / 2.0, r.w - 48.0 - if more { 78.0 } else { 58.0 }, 20.0)
}

/// What can be held of a line: a little beyond both of its ends.
pub const fn reach(line: Rect) -> Rect {
    Rect::new(line.x - 6.0, line.y, line.w + 12.0, line.h)
}

/// The line of what can be held: the other way round.
pub const fn held(reach: Rect) -> Rect {
    Rect::new(reach.x + 6.0, reach.y, reach.w - 12.0, reach.h)
}

/// What can be held in the card `r`: nearly its whole height.
pub fn grip(r: Rect, more: bool) -> Rect {
    reach(Rect { y: r.y + 6.0, h: r.h - 12.0, ..line(r, more) })
}

pub const fn arrow(r: Rect) -> Rect {
    Rect::new(r.x + r.w - 32.0, r.y + (r.h - 32.0) / 2.0, 26.0, 32.0)
}

/// `over`: is the mouse over its sign, over its arrow?
pub fn bar(g: &mut Gfx, t: &Theme, r: Rect, b: &Bar, over: (bool, bool)) {
    const PERCENT: Font = NAME.align(Align::Right);
    plate::card(g, t, r, R_LARGE);
    if b.button {
        plate::hover(g, t, sign(r), R_MEDIUM, over.0);
    }
    g.icon(b.icon, sign(r), 160, if b.value.is_some() { t.ink } else { t.dim.a(0.4) });
    let l = line(r, b.more);
    let Some(v) = b.value else {
        return g.text(b.none, Rect { w: r.x + r.w - l.x - 10.0, ..l }, SMALL, t.dim);
    };
    plate::slider(g, t, l, v, t.accent());
    // At the end of the card, or a little before the arrow there.
    let to = r.x + r.w - if b.more { 37.0 } else { 12.0 };
    g.text(&percent(v), Rect::new(l.x + l.w + 6.0, r.y, to - l.x - l.w - 6.0, r.h), PERCENT, t.dim);
    if b.more {
        plate::hover(g, t, arrow(r), R_MEDIUM, over.1);
        g.icon(MORE, arrow(r), 100, t.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_of_a_slider_card_do_not_touch() {
        for w in [230.0, 312.0] {
            let r = Rect::new(10.0, 20.0, w, BAR_H);
            for more in [false, true] {
                let (sign, grip, arrow) = (sign(r), grip(r, more), arrow(r));
                assert!(sign.x + sign.w <= grip.x + 0.1 && line(r, more).w > 90.0, "{w}");
                assert_eq!((held(grip).x, held(grip).w), (line(r, more).x, line(r, more).w));
                assert!(!more || grip.x + grip.w <= arrow.x && arrow.x + arrow.w <= r.x + r.w, "{w}");
            }
        }
    }
}
