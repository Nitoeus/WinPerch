//! With auto-hide off, who fixes windows entering under the dock, and when? Every fix also reaches the other
//! screen's dock as news; their numbers are limited so mutual fixes do not go on forever. If Windows still
//! takes the area back, it is let go: `fit` shortens overflowing windows.
//!
//! A dock that became lower leaves too much room behind if Windows keeps the old area. That is given back only
//! while the area still ends at a line of ours: another program may have reserved the rest.

use std::time::{Duration, Instant};

/// If this many fixes within this time did not hold, it is not tried again until the layout changes.
const WINDOW: Duration = Duration::from_secs(30);
const MOST: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    /// The area is in place.
    Fine,
    /// Request it from Windows again.
    Ask,
    /// Windows did not give it: narrow the area by hand.
    Narrow,
    /// Breaks too often: leave it alone. `true`: this is the first time.
    Wait(bool),
}

#[derive(Default)]
pub struct Room {
    /// Windows did not reserve room for this layout though asked; from now on it is always narrowed by hand.
    asked: bool,
    fixes: Vec<Instant>,
    tired: bool,
    /// Top of the strip asked for last, and those before it that the area or windows may still stand at.
    line: Option<i32>,
    old: Vec<i32>,
    given: usize,
}

impl Room {
    /// Screen or size changed: everything is tried from scratch. `line`: top of the strip now asked for; None while the
    /// dock hides by itself.
    pub fn renew(&mut self, line: Option<i32>) {
        let mut old = std::mem::take(&mut self.old);
        old.extend(self.line);
        old.retain(|l| line.is_some_and(|line| *l < line));
        *self = Self { line, old, ..Self::default() };
    }

    /// Earlier lines, above the one now asked for.
    pub fn old(&self) -> &[i32] {
        &self.old
    }

    /// The area ends at `bottom`: is that still an earlier line of ours? If not, the earlier ones are forgotten.
    pub fn too_much(&mut self, bottom: i32) -> bool {
        if self.given < MOST && self.old.contains(&bottom) {
            self.given += 1;
            return true;
        }
        self.old.clear();
        false
    }

    pub fn next(&mut self, free: bool, now: Instant) -> Step {
        if free {
            return Step::Fine;
        }
        self.fixes.retain(|t| now.duration_since(*t) < WINDOW);
        if self.tired || self.fixes.len() >= MOST {
            return Step::Wait(!std::mem::replace(&mut self.tired, true));
        }
        self.fixes.push(now);
        if std::mem::replace(&mut self.asked, true) { Step::Narrow } else { Step::Ask }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_once_then_narrows() {
        let (mut r, t) = (Room::default(), Instant::now());
        assert_eq!(r.next(true, t), Step::Fine);
        assert_eq!([r.next(false, t), r.next(false, t), r.next(true, t), r.next(false, t)], [Step::Ask, Step::Narrow, Step::Fine, Step::Narrow]);
        r.renew(None);
        assert_eq!(r.next(false, t), Step::Ask);
    }

    #[test]
    fn a_lower_dock_gives_back_only_its_own_room() {
        let mut r = Room::default();
        // Floating, then docked and full before the area was looked at.
        [1332, 1380, 1382].into_iter().for_each(|l| r.renew(Some(l)));
        // The same layout again does not lose them.
        r.renew(Some(1382));
        assert_eq!(r.old(), [1332, 1380]);
        assert!(r.too_much(1332) && !r.too_much(1382) && r.old().is_empty());
        // The area ends somewhere else: another program has reserved room there.
        [1332, 1382].into_iter().for_each(|l| r.renew(Some(l)));
        assert!(!r.too_much(1300) && r.old().is_empty());
        // Windows keeps putting the old area back.
        [1332, 1382].into_iter().for_each(|l| r.renew(Some(l)));
        assert_eq!((0..50).filter(|_| r.too_much(1332)).count(), MOST);
        // A higher dock, or one that hides, has nothing to give back here.
        [1382, 1332].into_iter().for_each(|l| r.renew(Some(l)));
        assert!(r.old().is_empty());
        r.renew(None);
        assert!(r.old().is_empty());
    }

    /// Two docks, each fix breaking the other's area.
    #[test]
    fn two_docks_do_not_fight_forever() {
        let (mut docks, mut free) = ([Room::default(), Room::default()], [false, false]);
        let (mut now, mut fixes) = (Instant::now(), 0);
        for turn in 0..6000 {
            let me = turn % 2;
            now += Duration::from_millis(100);
            if matches!(docks[me].next(free[me], now), Step::Ask | Step::Narrow) {
                fixes += 1;
                free = [me == 0, me == 1];
            }
        }
        // Even within ten minutes, only the first attempts per dock.
        assert!(fixes <= 2 * MOST, "{fixes}");
    }
}
