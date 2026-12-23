//! With auto-hide off, who fixes windows entering under the dock, and when? Every fix also reaches the other
//! screen's dock as news; their numbers are limited so mutual fixes do not go on forever. If Windows still
//! takes the area back, it is let go: `fit` shortens overflowing windows.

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
}

impl Room {
    /// Screen or size changed: everything is tried from scratch.
    pub fn renew(&mut self) {
        *self = Self::default();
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
        r.renew();
        assert_eq!(r.next(false, t), Step::Ask);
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
