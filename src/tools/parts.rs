//! Pieces several tools draw the same way: tabs, small notes, the question before unsaved work is lost, the outline of a cut.

use super::frame::BAR;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::i18n;
use crate::measure::{HEADING, R_LARGE, R_MEDIUM, R_SMALL, SMALL};
use crate::plate;
use crate::theme::Theme;

pub const LABEL: Font = Font::new(120, 500);

/// The pages of a window, side by side on one ground: their places and names. `over`: the one under the mouse.
pub fn tabs(g: &mut Gfx, t: &Theme, all: &[(Rect, &str)], open: usize, over: Option<usize>) {
    if let (Some((a, _)), Some((b, _))) = (all.first(), all.last()) {
        g.fill(Rect { w: b.x + b.w - a.x, ..*a }, R_MEDIUM, t.veil.a(0.06));
    }
    for (i, (r, name)) in all.iter().enumerate() {
        let r = r.inset(3.0);
        if i == open {
            plate::chosen(g, t, r, R_SMALL);
        } else {
            plate::hover(g, t, r, R_SMALL, over == Some(i));
        }
        g.text(name, r, LABEL.align(Align::Center), if i == open { t.ink } else { t.dim });
    }
}

/// Short text on a small plate, kept inside `room`.
pub fn pill(g: &mut Gfx, t: &Theme, text: &str, (middle, y): (f32, f32), room: Rect, font: Font) {
    let w = (g.width(text, font) + 22.0).min(room.w);
    let r = Rect::new((middle - w / 2.0).min(room.x + room.w - w).max(room.x), y, w, 27.0);
    g.fill(r, R_SMALL, t.surface);
    plate::card(g, t, r, R_SMALL);
    g.text(text, Rect::new(r.x, r.y, r.w, r.h), font.align(Align::Center), t.ink);
}

pub fn dialog(size: (f32, f32)) -> Rect {
    let (w, h) = (430.0, 156.0);
    Rect::new((size.0 - w) / 2.0, (size.1 - h) / 2.0, w, h)
}

/// Save first, do not save, stay.
pub fn answers(size: (f32, f32)) -> [Rect; 3] {
    let d = dialog(size);
    [0.0, 1.0, 2.0].map(|i| Rect::new(d.x + 18.0 + i * 134.0, d.y + d.h - 54.0, 126.0, 38.0))
}

/// Unsaved work is about to be lost. `over`: the answer under the mouse.
pub fn question(g: &mut Gfx, t: &Theme, size: (f32, f32), over: Option<usize>) {
    g.fill(Rect::new(0.0, BAR, size.0, size.1 - BAR), 0.0, Color(0.0, 0.0, 0.0, if t.light { 0.25 } else { 0.45 }));
    let d = dialog(size);
    g.fill(d, R_LARGE, t.surface);
    plate::card(g, t, d, R_LARGE);
    g.text(i18n::t("tools.paint.unsaved"), Rect::new(d.x + 20.0, d.y + 16.0, d.w - 40.0, 26.0), HEADING, t.ink);
    g.text(i18n::t("tools.paint.unsaved_more"), Rect::new(d.x + 20.0, d.y + 44.0, d.w - 40.0, 24.0), SMALL, t.dim);
    let texts = [i18n::t("editor.view.save"), i18n::t("tools.paint.discard"), i18n::t("tools.paint.cancel")];
    for (i, (r, text)) in answers(size).into_iter().zip(texts).enumerate() {
        let main = i == 0;
        plate::filled(g, t, r, R_MEDIUM, main.then(|| t.accent()));
        if over == Some(i) {
            g.fill(r, R_MEDIUM, if main { Color(1.0, 1.0, 1.0, 0.12) } else { t.hover() });
        }
        g.text(text, r, LABEL.align(Align::Center), if main { t.surface } else { t.ink });
    }
}

/// Outline `r` over the picture at `a`; `dark`: the rest of the picture is darkened.
pub fn outline(g: &mut Gfx, t: &Theme, a: Rect, r: Rect, dark: bool) {
    if dark {
        let shade = Color(0.0, 0.0, 0.0, 0.5);
        g.fill(Rect::new(a.x, a.y, a.w, r.y - a.y), 0.0, shade);
        g.fill(Rect::new(a.x, r.y + r.h, a.w, a.y + a.h - r.y - r.h), 0.0, shade);
        g.fill(Rect::new(a.x, r.y, r.x - a.x, r.h), 0.0, shade);
        g.fill(Rect::new(r.x + r.w, r.y, a.x + a.w - r.x - r.w, r.h), 0.0, shade);
    }
    // Two lines, one of which shows on any picture.
    g.stroke(r.inset(-2.0), 0.0, 1.0, Color(0.0, 0.0, 0.0, 0.5));
    g.stroke(r.inset(-1.0), 0.0, 1.5, if dark { Color::hex(0xFFFFFF) } else { t.accent() });
}
