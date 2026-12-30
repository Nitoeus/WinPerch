//! Battery: its charge at the end of the button, only on a computer with a battery.

use super::*;
use crate::i18n;
use crate::theme::percent;

pub struct Battery;

/// Battery by charge level; the bolt version while plugged in.
fn glyph(b: sys::Battery) -> char {
    let step = if b.percent >= 95 { 10 } else { b.percent as u32 / 10 };
    let code = match (b.plugged, step) {
        (false, 10) => 0xE83F,
        (false, n) => 0xE850 + n,
        (true, 10) => 0xEA93,
        (true, 9) => 0xE83E,
        (true, n) => 0xE85A + n,
    };
    char::from_u32(code).unwrap_or('\u{E850}')
}

fn charge(b: sys::Battery) -> String {
    percent(b.percent as f32 / 100.0)
}

impl Module for Battery {
    fn name(&self) -> &'static str {
        "battery"
    }

    fn width(&self, f: &Facts) -> Option<f32> {
        f.battery.map(|_| 58.0)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        let Some(b) = f.battery else { return };
        let text = charge(b);
        let w = g.width(&text, SMALL);
        let x = r.x + (r.w - 20.0 - w) / 2.0;
        g.icon(glyph(b), Rect::new(x, r.y, 16.0, r.h), 160, t.ink);
        g.text(&text, Rect::new(x + 20.0, r.y, w + 4.0, r.h), SMALL, t.ink);
    }

    fn label(&self, f: &Facts, _: f32) -> String {
        f.battery.map_or_else(String::new, |b| format!("{} {}", i18n::t("perch.pages.controls.battery"), charge(b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charging_has_its_own_sign_at_every_level() {
        let at = |percent, plugged| glyph(sys::Battery { percent, plugged });
        for p in 0..=100 {
            assert_ne!(at(p, true), at(p, false), "{p}");
        }
        assert_eq!([at(0, false), at(94, false), at(95, false)], ['\u{E850}', '\u{E859}', '\u{E83F}']);
        assert_eq!([at(0, true), at(89, true), at(90, true), at(100, true)], ['\u{E85A}', '\u{E862}', '\u{E83E}', '\u{EA93}']);
    }
}