//! Colours that change smoothly: a new theme flows into place, what is clicked answers with a short flash.
//!
//! Each window keeps its own `Flow`. While it draws, `theme` asks here for the colour of the moment; outside
//! drawing the colours are the final ones.

use crate::anim::Beat;
use crate::gfx::Color;
use crate::glide::{self, Glides};
use crate::{size, sys, theme};
use std::cell::Cell;
use std::time::Instant;

/// Seconds.
const TURN: f32 = 0.28;
const FLASH: f32 = 0.32;

pub const COUNT: usize = 9;
/// Every colour of a theme, in the order of `theme::Part`.
pub type Set = [Color; COUNT];

thread_local! {
    /// Colours being left and how far the new ones have come, 0..1.
    static LEAVING: Cell<Option<(Set, f32)>> = const { Cell::new(None) };
    static PRESSED: Cell<f32> = const { Cell::new(0.0) };
}

/// Colour `i` as it is at this moment; `new` is what it will be.
pub fn at(i: usize, new: Color) -> Color {
    LEAVING.get().map_or(new, |(old, k)| blend(old[i], new, k))
}

/// How strongly the clicked place still shines, 0..1.
pub fn pressed() -> f32 {
    PRESSED.get()
}

/// Unlike `Color::mix`, transparency changes too.
pub fn blend(a: Color, b: Color, k: f32) -> Color {
    let c = a.mix(b, k);
    Color(c.0, c.1, c.2, a.3 + (b.3 - a.3) * k)
}

#[derive(Default)]
pub struct Flow {
    last: Option<Set>,
    turn: Option<(Set, Instant)>,
    tap: Option<Instant>,
    glides: Glides,
    beat: Beat,
}

impl Flow {
    /// More frames are needed.
    pub fn moving(&self) -> bool {
        self.turn.is_some() || self.tap.is_some() || self.glides.moving()
    }

    pub fn tap(&mut self) {
        if sys::animated() {
            self.tap = Some(Instant::now());
        }
    }

    /// Before drawing a frame; `end` after it.
    pub fn begin(&mut self, dark: bool) {
        let new = theme::set(dark);
        if let Some(old) = self.last.replace(new).filter(|old| changed(old, &new)) {
            // Turning back midway starts from what is on screen.
            let shown = self.turn.map_or(old, |(from, at)| mixed(&from, &old, part(at, TURN)));
            self.turn = (sys::animated() && !size::dyeing()).then(|| (shown, Instant::now()));
        }
        let turn = self.turn.map(|(from, at)| (from, part(at, TURN))).filter(|(_, k)| *k < 1.0);
        let tap = self.tap.map(|at| part(at, FLASH)).filter(|k| *k < 1.0);
        if turn.is_none() {
            self.turn = None;
        }
        if tap.is_none() {
            self.tap = None;
        }
        LEAVING.set(turn.map(|(from, k)| (from, ease(k))));
        PRESSED.set(tap.map_or(0.0, |k| (1.0 - k).powi(2)));
        if !sys::animated() {
            return;
        }
        let dt = if self.glides.moving() {
            self.beat.tick() * sys::tempo()
        } else {
            self.beat.start();
            0.0
        };
        glide::begin(std::mem::take(&mut self.glides), dt);
    }

    pub fn end(&mut self) {
        self.glides = glide::end();
        rest();
    }
}

/// The next window on this thread draws with its own colours.
fn rest() {
    LEAVING.set(None);
    PRESSED.set(0.0);
}

fn part(from: Instant, seconds: f32) -> f32 {
    (from.elapsed().as_secs_f32() * sys::tempo() / seconds).min(1.0)
}

fn ease(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

fn mixed(from: &Set, to: &Set, k: f32) -> Set {
    std::array::from_fn(|i| blend(from[i], to[i], ease(k)))
}

/// The transparency slider must follow the hand: the glass alone does not count as a new theme.
fn changed(old: &Set, new: &Set) -> bool {
    old.iter().zip(new).enumerate().any(|(i, (a, b))| i != theme::Part::Glass as usize && a != b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Set = [Color::hex(0xFFFFFF); COUNT];
    const NIGHT: Set = [Color::hex(0x000000); COUNT];

    #[test]
    fn colours_start_at_the_old_and_end_at_the_new() {
        assert_eq!((mixed(&NIGHT, &DAY, 0.0), mixed(&NIGHT, &DAY, 1.0)), (NIGHT, DAY));
        LEAVING.set(Some((NIGHT, 0.5)));
        assert!((at(0, DAY[0]).0 - 0.5).abs() < 0.01);
        rest();
        assert_eq!(at(0, DAY[0]), DAY[0]);
    }

    #[test]
    fn transparency_blends_too() {
        assert!((blend(DAY[0].a(0.2), DAY[0].a(0.8), 0.5).3 - 0.5).abs() < 0.001);
    }

    #[test]
    fn sliding_the_glass_is_not_a_new_theme() {
        let mut other = DAY;
        other[theme::Part::Glass as usize] = NIGHT[0];
        assert!(!changed(&DAY, &other) && changed(&DAY, &NIGHT));
    }

    /// Dark to light and back again midway, as a window goes through it.
    #[test]
    fn no_colour_jumps_when_the_theme_turns() {
        if !sys::animated() {
            return;
        }
        let mut f = Flow::default();
        let light = || theme::theme(false).surface.0;
        f.begin(true);
        rest();
        let (dark, bright) = (theme::theme(true).surface.0, light());
        let (mut before, mut frames) = (dark, 0);
        let until = Instant::now() + std::time::Duration::from_secs(3);
        loop {
            // The first half goes to light, then the user changes their mind.
            let to_dark = before > (dark + bright) / 2.0 || frames > 0;
            frames += to_dark as u32;
            f.begin(to_dark);
            let now = theme::theme(to_dark).surface.0;
            rest();
            assert!((now - before).abs() < 0.35, "jumped from {before} to {now}");
            before = now;
            if !f.moving() || Instant::now() > until {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        assert!(frames > 1 && before == dark && !f.moving());
    }

    #[test]
    fn a_flow_comes_to_rest() {
        let mut f = Flow::default();
        f.begin(true);
        assert!(!f.moving(), "the first frame has nothing to leave");
        f.turn = Some((DAY, Instant::now() - std::time::Duration::from_secs(1)));
        f.tap = Some(Instant::now() - std::time::Duration::from_secs(1));
        assert!(f.moving());
        f.begin(true);
        assert!(!f.moving() && LEAVING.get().is_none() && pressed() == 0.0);
        rest();
    }
}
