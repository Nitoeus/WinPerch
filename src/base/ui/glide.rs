//! Small motions inside a window: a switch crossing over, the ground of the chosen one going to the next, a list
//! sliding. The drawing code says where something should be and gets where it is at this moment.
//!
//! Each window keeps its own `Glides` inside its `Flow`. What was not drawn in the previous frame starts at rest,
//! and outside drawing everything is where it should be, so clicks never wait for a motion.

use crate::anim::Spring;
use crate::gfx::Rect;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Approximate duration of each kind of motion (s).
pub const HOVER_IN: f32 = 0.12;
pub const HOVER_OUT: f32 = 0.26;
pub const CROSS: f32 = 0.24;
pub const SCROLL: f32 = 0.30;
pub const TURN: f32 = 0.32;

#[derive(Default)]
pub struct Glides(HashMap<u64, Glide>);

struct Glide {
    spring: Spring,
    /// Drawn in this frame.
    seen: bool,
    /// Which one of the pages is open and the side it came from; only `turn` uses them.
    page: i32,
    side: f32,
}

thread_local! {
    /// Motions of the window being drawn.
    static NOW: RefCell<Option<Glides>> = const { RefCell::new(None) };
    static SCOPE: Cell<u64> = const { Cell::new(0) };
}

impl Glides {
    pub fn moving(&self) -> bool {
        self.0.values().any(|g| !g.spring.settled())
    }
}

/// Before a frame; `end` after it gives the motions back.
pub fn begin(mut all: Glides, dt: f32) {
    all.0.retain(|_, g| std::mem::take(&mut g.seen));
    all.0.values_mut().for_each(|g| g.spring.step(dt));
    SCOPE.set(0);
    NOW.set(Some(all));
}

pub fn end() -> Glides {
    NOW.take().unwrap_or_default()
}

/// What is drawn from here on belongs to this page: things at the same place on two pages are not the same thing.
pub fn scope(page: impl Hash) {
    SCOPE.set(0);
    SCOPE.set(name(page));
}

fn name(key: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    (SCOPE.get(), key).hash(&mut h);
    h.finish()
}

/// Tells apart things of the same kind by their place.
pub fn spot(r: Rect) -> (u32, u32) {
    (r.x.to_bits(), r.y.to_bits())
}

fn with<R>(key: impl Hash, rest: f32, f: impl FnOnce(&mut Glide) -> R) -> Option<R> {
    let key = name(key);
    NOW.with_borrow_mut(|all| {
        let new = || Glide { spring: Spring::new(rest, CROSS, 1.0), seen: true, page: 0, side: 0.0 };
        let g = all.as_mut()?.0.entry(key).or_insert_with(new);
        g.seen = true;
        Some(f(g))
    })
}

/// Value on its way to `target`.
pub fn to(key: impl Hash, target: f32, seconds: f32) -> f32 {
    let step = |g: &mut Glide| {
        g.spring.tune(seconds, 1.0);
        g.spring.target = target;
        g.spring.value
    };
    with(key, target, step).unwrap_or(target)
}

/// 0..1 for something that is on or off.
pub fn on(key: impl Hash, on: bool, seconds: f32) -> f32 {
    to(key, on as u8 as f32, seconds).clamp(0.0, 1.0)
}

/// Rectangle on its way to `r`.
pub fn place(key: impl Hash, r: Rect) -> Rect {
    let side = |i: u8, v: f32| to((&key, i), v, CROSS);
    Rect::new(side(0, r.x), side(1, r.y), side(2, r.w), side(3, r.h))
}

/// How far the open page has come, 0..1, and the side it comes from: 1 for a later one, -1 for an earlier one.
pub fn turn(key: impl Hash, page: i32) -> (f32, f32) {
    let step = |g: &mut Glide| {
        if g.side == 0.0 {
            (g.page, g.side) = (page, 1.0);
        } else if g.page != page {
            g.side = if page > g.page { 1.0 } else { -1.0 };
            g.page = page;
            g.spring.snap(0.0);
            g.spring.tune(TURN, 1.0);
            g.spring.target = 1.0;
        }
        (g.spring.value.clamp(0.0, 1.0), g.side)
    };
    with(key, 1.0, step).unwrap_or((1.0, 1.0))
}

/// Visibility of a page that has come this far: readable early, so that no empty moment is seen between two pages.
pub fn shown(k: f32) -> f32 {
    (0.35 + 1.6 * k).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws `n` frames of `f`; returns what the last one gave.
    fn frames<R>(all: &mut Glides, n: usize, mut f: impl FnMut() -> R) -> R {
        let mut last = None;
        for _ in 0..n {
            begin(std::mem::take(all), 1.0 / 60.0);
            last = Some(f());
            *all = end();
        }
        last.unwrap()
    }

    #[test]
    fn starts_at_rest_moves_and_stops() {
        let mut all = Glides::default();
        assert_eq!((frames(&mut all, 1, || to("a", 5.0, 0.2)), all.moving()), (5.0, false));
        assert_eq!(frames(&mut all, 1, || to("a", 9.0, 0.2)), 5.0);
        assert!(all.moving());
        let mid = frames(&mut all, 3, || to("a", 9.0, 0.2));
        assert!(mid > 5.0 && mid < 9.0);
        assert_eq!((frames(&mut all, 60, || to("a", 9.0, 0.2)), all.moving()), (9.0, false));
    }

    #[test]
    fn what_is_no_longer_drawn_is_forgotten() {
        let mut all = Glides::default();
        frames(&mut all, 1, || to("a", 0.0, 0.2));
        frames(&mut all, 1, || to("a", 9.0, 0.2));
        frames(&mut all, 2, || ());
        assert!(all.0.is_empty() && !all.moving());
        assert_eq!(frames(&mut all, 1, || to("a", 9.0, 0.2)), 9.0);
    }

    #[test]
    fn the_same_place_on_another_page_is_something_else() {
        let mut all = Glides::default();
        frames(&mut all, 1, || (scope(1), to("a", 0.0, 0.2)));
        assert_eq!(frames(&mut all, 1, || (scope(2), to("a", 9.0, 0.2))).1, 9.0);
    }

    #[test]
    fn pages_come_from_their_side() {
        let mut all = Glides::default();
        assert_eq!(frames(&mut all, 1, || turn("p", 3)), (1.0, 1.0));
        assert_eq!(frames(&mut all, 1, || turn("p", 5)), (0.0, 1.0));
        assert_eq!(frames(&mut all, 1, || turn("p", 1)), (0.0, -1.0));
        assert_eq!(frames(&mut all, 90, || turn("p", 1)), (1.0, -1.0));
    }

    #[test]
    fn outside_drawing_everything_is_in_place() {
        assert_eq!((to("a", 7.0, 0.2), turn("p", 2)), (7.0, (1.0, 1.0)));
    }
}
