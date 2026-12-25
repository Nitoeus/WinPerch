//! Colours as people pick them: hue, saturation and brightness, or typed as "#4CC2FF".

use crate::gfx::Color;

/// Each part is 0..1.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    /// 0xRRGGBB.
    pub fn rgb(self) -> u32 {
        let part = |n: f32| {
            let k = (n + self.h * 6.0) % 6.0;
            let c = self.v - self.v * self.s * k.min(4.0 - k).clamp(0.0, 1.0);
            (c.clamp(0.0, 1.0) * 255.0).round() as u32
        };
        part(5.0) << 16 | part(3.0) << 8 | part(1.0)
    }

    pub fn color(self) -> Color {
        Color::hex(self.rgb())
    }

    /// Black and grey have no hue, black no saturation either: those stay as they were.
    pub fn take(&mut self, rgb: u32) {
        let Color(r, g, b, _) = Color::hex(rgb);
        let (top, low) = (r.max(g).max(b), r.min(g).min(b));
        let d = top - low;
        self.v = top;
        if top == 0.0 {
            return;
        }
        self.s = d / top;
        if d == 0.0 {
            return;
        }
        let sixth = if top == r { (g - b) / d } else if top == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        self.h = (sixth / 6.0).rem_euclid(1.0);
    }
}

pub fn text(rgb: u32) -> String {
    format!("#{rgb:06X}")
}

/// "#4CC2FF", "4cc2ff" or the short "#4CF".
pub fn parse(text: &str) -> Option<u32> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(t, 16).ok()?;
    match t.len() {
        6 => Some(v),
        3 => Some([v >> 8, v >> 4 & 15, v & 15].into_iter().fold(0, |all, d| all << 8 | d * 17)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for rgb in [0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0xFFFFFF, 0x000000, 0x4CC2FF, 0x352118, 0x7A5A30, 0x010203] {
            let mut c = Hsv::default();
            c.take(rgb);
            assert_eq!(c.rgb(), rgb, "{rgb:06X} {c:?}");
        }
        assert_eq!(Hsv { h: 1.0, s: 1.0, v: 1.0 }.rgb(), 0xFF0000);
    }

    #[test]
    fn grey_and_black_keep_the_hue() {
        let mut c = Hsv { h: 0.6, s: 0.8, v: 1.0 };
        c.take(0x000000);
        assert_eq!(c, Hsv { h: 0.6, s: 0.8, v: 0.0 });
        c.take(0x808080);
        assert_eq!((c.h, c.s), (0.6, 0.0));
    }

    #[test]
    fn typed_colours_are_read() {
        assert_eq!([parse("#4CC2FF"), parse(" 4cc2ff "), parse("#4cf")], [Some(0x4CC2FF), Some(0x4CC2FF), Some(0x44CCFF)]);
        assert!(["", "#", "12", "#12345", "#1234567", "+12345", "zzzzzz", "#ığü"].into_iter().all(|t| parse(t).is_none()));
        assert_eq!(parse(&text(0x00AB0C)), Some(0x00AB0C));
    }
}
