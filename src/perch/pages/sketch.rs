//! Tiny pictures of a choice in settings: a screen with the dock or perch on it.

use super::*;

/// Draws choice `i` inside the little screen `r`.
pub type Sketch = fn(&mut Gfx, &Theme, Rect, usize);

/// Room of the name below the little screen.
pub const NAME_H: f32 = 19.0;

/// The little screen and its name below. `picked`: chosen, `over`: under the cursor.
pub fn choice(g: &mut Gfx, t: &Theme, r: Rect, name: &str, (picked, over): (bool, bool), sketch: impl FnOnce(&mut Gfx, Rect)) {
    let screen = Rect { h: r.h - NAME_H, ..r };
    g.fill(screen, R_SMALL, t.veil.a(0.07));
    plate::hover(g, t, screen, R_SMALL, over);
    g.push_clip(screen, R_SMALL);
    sketch(g, screen);
    g.pop_clip();
    if picked {
        g.stroke(screen.inset(-2.0), R_SMALL + 2.0, 2.0, t.accent());
    }
    g.text(name, Rect::new(r.x, r.y + r.h - 16.0, r.w, 16.0), TINY.align(Align::Center), if picked { t.ink } else { t.dim });
}

/// Floating, resting on the edge, or as wide as the screen.
pub fn dock_shape(g: &mut Gfx, t: &Theme, r: Rect, i: usize) {
    let h = 9.0;
    let w = if i == 2 { r.w } else { r.w * 0.56 };
    let bar = Rect::new(r.x + (r.w - w) / 2.0, r.y + r.h - h - if i == 0 { 4.0 } else { 0.0 }, w, h);
    // What sticks out below the screen is cut off: the bar on the edge has no lower corners.
    let shape = if i == 0 { bar } else { Rect { h: h + 6.0, ..bar } };
    g.fill(shape, if i == 2 { 0.0 } else { 4.0 }, t.ink.a(0.25));
    for n in 0..4 {
        let dot = Rect::new(r.x + r.w / 2.0 - 15.5 + n as f32 * 8.5, bar.y + 2.0, 5.0, 5.0);
        g.fill(dot, 1.5, if n == 0 { t.accent() } else { t.ink.a(0.55) });
    }
}

/// How much the icon under the cursor grows.
pub fn growth(g: &mut Gfx, t: &Theme, r: Rect, i: usize) {
    let sides = [[9.0, 9.0, 9.0], [9.5, 12.0, 9.5], [12.0, 18.0, 12.0]][i];
    let (middle, floor) = (r.x + r.w / 2.0, r.y + r.h - 7.0);
    for (n, side) in sides.into_iter().enumerate() {
        let at = Rect::new(middle + (n as f32 - 1.0) * 20.0 - side / 2.0, floor - side, side, side);
        g.fill(at, side * 0.28, if n == 1 { t.accent() } else { t.ink.a(0.4) });
    }
}

/// What is left of the perch above a maximised window: a line, all of it, nothing.
pub fn over_window(g: &mut Gfx, t: &Theme, r: Rect, i: usize) {
    for (n, w) in [0.5, 0.72, 0.36].into_iter().enumerate() {
        g.fill(Rect::new(r.x + 10.0, r.y + 14.0 + n as f32 * 6.0, (r.w - 20.0) * w, 2.5), 1.2, t.ink.a(0.18));
    }
    let middle = r.x + r.w / 2.0;
    match i {
        0 => g.fill(Rect::new(middle - 13.0, r.y, 26.0, 2.5), 1.2, t.accent()),
        1 => g.fill(Rect::new(middle - 17.0, r.y - 5.0, 34.0, 14.0), 5.0, t.accent()),
        _ => {}
    }
}
