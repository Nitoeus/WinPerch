//! Microphone, as part of quick settings: its button there and the mark that shows it is muted.

use super::Facts;
use crate::gfx::{Gfx, Rect};

pub fn muted(f: &Facts) -> bool {
    f.mic == Some(true)
}

pub fn icon(f: &Facts) -> char {
    if muted(f) { '\u{EC54}' } else { '\u{E720}' }
}

/// Red dot at the upper right of the icon in the middle of `r`.
pub fn mark(g: &mut Gfx, r: Rect) {
    const DOT: f32 = 7.0;
    g.fill(Rect::new(r.x + r.w / 2.0 + 4.0, r.y + r.h / 2.0 - 11.0, DOT, DOT), DOT / 2.0, super::RED);
}
