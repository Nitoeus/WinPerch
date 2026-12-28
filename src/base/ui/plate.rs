//! What gives the glass depth: cards standing on it.

use crate::flow::blend;
use crate::glide::{self, CROSS, HOVER_IN, HOVER_OUT, spot};
use crate::gfx::{Align, Color, Gfx, Rect};
use crate::options::{self, Opt};
use crate::measure::{R_MEDIUM, R_SMALL, SMALL, TINY};
use crate::theme::Theme;

const BLACK: Color = Color::hex(0x000000);

/// A card: lighter than the glass, with a barely visible line around it. On a light background it also casts a faint
/// shadow, so it stands out even on pure white.
pub fn card(g: &Gfx, t: &Theme, r: Rect, radius: f32) {
    if t.light {
        for (d, dark) in [(2.0, 0.018), (1.0, 0.035)] {
            let around = r.inset(-d);
            g.stroke(Rect { y: around.y + 0.5, ..around }, radius + d, 1.0, BLACK.a(dark));
        }
    }
    g.fill(r, radius, t.board());
    g.edge(r, radius, 0.0, t.edge());
}

/// A card, or the same place filled with a colour while it is on.
pub fn filled(g: &Gfx, t: &Theme, r: Rect, radius: f32, on: Option<Color>) {
    match on {
        Some(c) => g.fill(r, radius, c),
        None => card(g, t, r, radius),
    }
}

/// Ground of the chosen one among several: a tab, a row, an option. What is switched on is filled with the accent instead.
pub fn chosen(g: &Gfx, t: &Theme, r: Rect, radius: f32) {
    g.fill(r, radius, t.accent().a(if t.light { 0.16 } else { 0.24 }));
}

/// The same for a group the choice moves within: the ground slides from the old one to the new. `group`: its name.
pub fn chosen_of(g: &Gfx, t: &Theme, group: impl std::hash::Hash, r: Rect, radius: f32) {
    chosen(g, t, glide::place(("chosen", group), r), radius);
}

/// Lights up while the mouse is `over` it; called for every frame, so that it also goes out softly.
pub fn hover(g: &Gfx, t: &Theme, r: Rect, radius: f32, over: bool) {
    let k = glide::on(("hover", spot(r)), over, if over { HOVER_IN } else { HOVER_OUT });
    if k > 0.0 {
        let c = t.hover();
        g.fill(r, radius, c.a(c.3 * k));
    }
}

/// Ground of a program: brighter than `hover`, since its icon has no ground of its own.
pub fn hover_app(g: &Gfx, t: &Theme, r: Rect, radius: f32, over: bool) {
    let k = glide::on(("hover", spot(r)), over, if over { HOVER_IN } else { HOVER_OUT });
    if k > 0.0 {
        let c = t.hover();
        g.fill(r, radius, c.a((1.7 * k).min(1.0 / c.3)));
    }
}

/// How much larger what stands in `r` is while the mouse is `over` it: 1 at rest. Follows the icon growth of the dock.
pub fn growth(r: Rect, over: bool) -> f32 {
    let most = [0.0, 0.12, 0.2][options::get(Opt::Growth).min(2) as usize];
    1.0 + most * glide::on(("grown", spot(r)), over, if over { HOVER_IN } else { HOVER_OUT })
}

/// Place of a program's icon, a little larger while the mouse is `over` it.
pub fn grown(r: Rect, over: bool) -> Rect {
    r.inset(-r.w * (growth(r, over) - 1.0) / 2.0)
}

/// One of the options that stand side by side.
pub fn choice(g: &mut Gfx, t: &Theme, r: Rect, name: &str, picked: bool, over: bool) {
    if picked {
        // One row holds one choice.
        chosen_of(g, t, ("choice", r.y.to_bits()), r, R_SMALL);
    } else {
        hover(g, t, r, R_SMALL, over);
    }
    g.text(name, r, TINY.align(Align::Center), if picked { t.ink } else { t.dim });
}

/// A button with a text.
pub fn button(g: &mut Gfx, t: &Theme, r: Rect, name: &str, over: bool) {
    g.fill(r, R_SMALL, t.veil.a(if t.light { 0.06 } else { 0.08 }));
    hover(g, t, r, R_SMALL, over);
    g.text(name, r, SMALL.align(Align::Center), t.ink);
}

/// A big button with an icon over its name: filled while on. `there` is false for what this computer lacks.
pub fn tile(g: &mut Gfx, t: &Theme, r: Rect, (icon, name): (char, &str), on: bool, over: bool, there: bool) {
    let k = glide::on(("tile", spot(r)), on, CROSS);
    if k < 1.0 {
        card(g, t, r, R_MEDIUM);
    }
    if k > 0.0 {
        g.fill(r, R_MEDIUM, t.accent().a(k));
    }
    hover(g, t, r, R_MEDIUM, over);
    let ink = blend(if there { t.ink } else { t.dim.a(0.5) }, t.surface, k);
    let top = r.y + (r.h - 43.0) / 2.0;
    g.icon(icon, Rect::new(r.x, top, r.w, 22.0), 170, ink);
    g.text(name, Rect::new(r.x + 2.0, top + 27.0, r.w - 4.0, 16.0), TINY.align(Align::Center), ink);
}

/// Thin line and round knob; `v`: 0..1.
pub fn slider(g: &Gfx, t: &Theme, r: Rect, v: f32, accent: Color) {
    let mid = r.y + r.h / 2.0;
    let line = |w: f32| Rect::new(r.x, mid - 2.0, w, 4.0);
    g.fill(line(r.w), 2.0, accent.a(0.35));
    g.fill(line(r.w * v), 2.0, accent);
    g.fill(Rect::new(r.x + r.w * v - 7.0, mid - 7.0, 14.0, 14.0), 7.0, if t.light { accent } else { t.ink });
}

/// A switch in `r`, on or off.
pub fn switch(g: &Gfx, t: &Theme, r: Rect, on: bool, over: bool) {
    let k = glide::on(("switch", spot(r)), on, CROSS);
    let lit = glide::on(("switch over", spot(r)), over, if over { HOVER_IN } else { HOVER_OUT });
    g.fill(r, r.h / 2.0, blend(t.veil.a(0.18 + 0.10 * lit), t.accent(), k));
    let knob = r.h - 6.0;
    let x = r.x + 3.0 + (r.w - knob - 6.0) * k;
    g.fill(Rect::new(x, r.y + 3.0, knob, knob), knob / 2.0, blend(t.ink, t.surface, k));
}
