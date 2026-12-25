//! How the sound bars look: the user's choices, and from them the place, height and colour of every bar.

use crate::bands::{BANDS, Levels};
use crate::gfx::{Color, Gfx, Rect};
use crate::options::{self, Opt};
use crate::size::Dye;
use crate::theme::Theme;

/// Room the highest bars need.
pub const TALLEST: f32 = HEIGHTS[2];
const HEIGHTS: [f32; 3] = [16.0, 26.0, 38.0];
const WIDTHS: [f32; 3] = [2.0, 3.0, 5.0];
/// Space between two bars.
const GAPS: [f32; 3] = [8.0, 4.0, 2.0];
/// How solid a bar is at its foot and at its top.
const SOLID: [(f32, f32); 3] = [(0.55, 0.2), (0.9, 0.45), (1.0, 1.0)];
/// On a wide dock the bars move apart instead of growing in number.
const MOST: usize = 200;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paint {
    Accent,
    Rainbow,
    /// White on dark, black on light.
    Plain,
    /// Picked by the user, shown just as it is: no text has to be read on it.
    Own,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub height: f32,
    pub width: f32,
    pub gap: f32,
    pub solid: (f32, f32),
    pub paint: Paint,
    /// Deep notes in the middle, high ones at both ends.
    pub middle: bool,
}

impl Look {
    pub fn now() -> Self {
        let at = |o: Opt| options::get(o) as usize;
        Self {
            height: HEIGHTS[at(Opt::WaveHeight)],
            width: WIDTHS[at(Opt::WaveWidth)],
            gap: GAPS[at(Opt::WaveDensity)],
            solid: SOLID[at(Opt::WaveSolid)],
            paint: [Paint::Accent, Paint::Rainbow, Paint::Plain, Paint::Own][at(Opt::WaveColor)],
            middle: options::on(Opt::WaveMiddle),
        }
    }

    /// Left edges of the bars on a dock bar; its round corners stay free.
    pub fn places(&self, bar: Rect, radius: f32) -> Vec<f32> {
        let (x, w) = (bar.x + radius, bar.w - 2.0 * radius);
        let n = ((w / (self.width + self.gap)) as usize).clamp(2, MOST);
        let step = (w - self.width) / (n - 1) as f32;
        (0..n).map(|i| x + i as f32 * step).collect()
    }

    /// Height of bar `i` of `n`, 0..1; there may be more bars than levels.
    pub fn level(&self, levels: &Levels, i: usize, n: usize) -> f32 {
        let along = i as f32 / (n - 1).max(1) as f32;
        let along = if self.middle { (2.0 * along - 1.0).abs() } else { along };
        let at = along * (BANDS - 1) as f32;
        let (a, k) = (at as usize, at.fract());
        levels[a] + (levels[(a + 1).min(BANDS - 1)] - levels[a]) * k
    }

    pub fn color(&self, t: &Theme, i: usize, n: usize) -> Color {
        match self.paint {
            Paint::Accent => t.accent(),
            Paint::Plain => t.ink,
            Paint::Own => Dye::Bars.picked().map_or(t.accent(), Color::hex),
            Paint::Rainbow => hue(i as f32 / n as f32, t.light),
        }
    }

    /// Draws the bars as the compositor shows them; `bar`: what they stand on.
    pub fn draw(&self, g: &Gfx, t: &Theme, bar: Rect, radius: f32, levels: &Levels) {
        let all = self.places(bar, radius);
        for (i, x) in all.iter().enumerate() {
            let (h, color) = (self.height * self.level(levels, i, all.len()), self.color(t, i, all.len()));
            if h > 0.0 {
                g.fade(Rect::new(*x, bar.y - h, self.width, h), 0.0, color.a(self.solid.1), color.a(self.solid.0));
            }
        }
    }
}

/// Colour at this place of the rainbow; darker on a light theme so it can be seen.
fn hue(at: f32, light: bool) -> Color {
    let part = |shift: f32| {
        let d = ((at + shift).fract() * 6.0 - 3.0).abs() - 1.0;
        let v = d.clamp(0.0, 1.0);
        if light { v * 0.75 } else { 0.3 + v * 0.7 }
    };
    let byte = |v: f32| (v * 255.0).round() as u32;
    Color::hex(byte(part(0.0)) << 16 | byte(part(2.0 / 3.0)) << 8 | byte(part(1.0 / 3.0)))
}

/// A made-up song for the preview at this second: a drum, a melody that wanders and a light rattle on top.
pub fn song(at: f32) -> Levels {
    let drum = (1.0 - (at * 2.0).fract() * 2.2).max(0.0);
    let rattle = (1.0 - (at * 8.0).fract() * 1.6).max(0.0);
    let tune = 0.42 + 0.22 * (at * 1.3).sin();
    std::array::from_fn(|i| {
        let x = i as f32 / (BANDS - 1) as f32;
        let near = |middle: f32, wide: f32| (-((x - middle) / wide).powi(2)).exp();
        let shiver = 0.75 + 0.25 * (at * 9.0 + i as f32 * 1.9).sin();
        ((near(0.03, 0.12) * drum + near(tune, 0.16) * 0.75 + near(tune + 0.25, 0.08) * 0.45 + near(0.9, 0.12) * rattle * 0.4) * shiver).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_look() -> impl Iterator<Item = Look> {
        let usual = Look::now();
        HEIGHTS.into_iter().flat_map(move |height| WIDTHS.into_iter().flat_map(move |width| GAPS.into_iter().flat_map(move |gap| [false, true].map(|middle| Look { height, width, gap, middle, ..usual }))))
    }

    #[test]
    fn bars_stay_between_the_round_corners() {
        for look in every_look() {
            for w in [120.0, 640.0, 880.0, 3840.0] {
                let all = look.places(Rect::new(20.0, 0.0, w, 48.0), 14.0);
                assert!(all.len() <= MOST && all.windows(2).all(|p| p[1] - p[0] >= look.width + 1.5), "{look:?} {w}");
                assert!(all[0] >= 34.0 && all[all.len() - 1] + look.width <= 20.0 + w - 14.0 + 0.01, "{look:?} {w}");
            }
        }
    }

    #[test]
    fn more_bars_than_levels_fill_the_gaps() {
        let levels: Levels = std::array::from_fn(|i| i as f32 / (BANDS - 1) as f32);
        let side = Look { middle: false, ..Look::now() };
        for n in [2, 48, 120] {
            assert!((0..n).all(|i| (side.level(&levels, i, n) - i as f32 / (n - 1) as f32).abs() < 0.001), "{n}");
        }
        let middle = Look { middle: true, ..side };
        assert!(middle.level(&levels, 0, 101) == 1.0 && middle.level(&levels, 100, 101) == 1.0 && middle.level(&levels, 50, 101) == 0.0);
    }

    #[test]
    fn the_made_up_song_moves() {
        let all: Vec<Levels> = (0..60).map(|i| song(i as f32 / 30.0)).collect();
        assert!(all.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        assert!(all.iter().any(|l| l[1] > 0.6) && all.iter().any(|l| l[1] < 0.2));
    }
}
