//! Stopwatch. It keeps the moment it was started, so it goes on counting while the window is closed.

use crate::sys;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Laps kept; more are of no use to anyone.
const MOST: usize = 99;

#[derive(Default, Debug, PartialEq, Clone)]
pub struct Watch {
    /// When it was last started, in ms since 1970; None: standing.
    since: Option<i64>,
    /// Counted before that, in ms.
    before: i64,
    /// What it showed at each lap.
    pub laps: Vec<i64>,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Watch {
    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    /// Never started, or cleared.
    pub fn fresh(&self) -> bool {
        *self == Self::default()
    }

    pub fn total(&self, now: i64) -> i64 {
        self.before + self.since.map_or(0, |s| (now - s).max(0))
    }

    pub fn turn(&mut self, now: i64) {
        if self.running() {
            (self.before, self.since) = (self.total(now), None);
        } else {
            self.since = Some(now);
        }
    }

    pub fn lap(&mut self, now: i64) {
        if self.running() && self.laps.len() < MOST {
            self.laps.push(self.total(now));
        }
    }

    /// Length of a lap.
    pub fn length(&self, i: usize) -> i64 {
        self.laps[i] - if i > 0 { self.laps[i - 1] } else { 0 }
    }

    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut numbers = text.split_whitespace().map_while(|n| n.parse::<i64>().ok());
        let since = numbers.next().filter(|s| *s > 0);
        Self { since, before: numbers.next().unwrap_or(0), laps: numbers.take(MOST).collect() }
    }

    pub fn save(&self, path: &Path) {
        let all = [self.since.unwrap_or(0), self.before].iter().chain(&self.laps).map(|n| n.to_string()).collect::<Vec<_>>();
        sys::write_safely(path, &all.join(" "));
    }
}

/// "02:07.35", with hours once there are any.
pub fn text(ms: i64) -> String {
    let (h, m, s, c) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms / 10 % 100);
    if h > 0 { format!("{h}:{m:02}:{s:02}.{c:02}") } else { format!("{m:02}:{s:02}.{c:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_counts_only_while_running() {
        let mut w = Watch::default();
        w.turn(1000);
        w.lap(3500);
        w.lap(4000);
        w.turn(6000);
        w.lap(7000);
        assert_eq!((w.total(9000), w.laps.clone(), w.length(0), w.length(1)), (5000, vec![2500, 3000], 2500, 500));
        w.turn(10_000);
        assert_eq!(w.total(10_500), 5500);
        // The clock was set back.
        assert_eq!(w.total(2000), 5000);
        let file = std::env::temp_dir().join(format!("winperch-watch-{}", std::process::id()));
        w.save(&file);
        assert_eq!(Watch::load(&file), w);
        std::fs::remove_file(&file).unwrap();
        assert!(Watch::load(&file).fresh());
        assert_eq!((text(127_350), text(3_600_000)), ("02:07.35".into(), "1:00:00.00".into()));
    }
}
