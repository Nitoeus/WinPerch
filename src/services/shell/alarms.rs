//! Alarms. The clock changes the file, the perch rings; after either writes it tells the other to read it again.

use crate::{disk, own, sys};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::PCWSTR;

/// The alarms on the disk have changed.
pub const WM_ALARMS: u32 = WM_APP + 9;
const DAY: i64 = 86_400;
pub const SNOOZE_MIN: i64 = 5;
/// One found later than this (the computer was off or asleep) no longer rings; it is only told.
const LATE: i64 = 10 * 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Alarm {
    pub id: u64,
    /// Minute of the day.
    pub at: i64,
    /// One bit per day, Monday first; 0: rings once.
    pub days: u8,
    pub on: bool,
    /// When it rings next: local time, seconds since 1970.
    pub next: i64,
    pub name: String,
}

impl Alarm {
    /// Turns it on, or sets it again after a change.
    pub fn set(&mut self, now: i64) {
        self.on = true;
        self.next = next_ring(self.at, self.days, now);
    }

    fn rang(&mut self, now: i64) {
        self.on = self.days != 0;
        self.next = next_ring(self.at, self.days, now);
    }
}

/// The first such minute after `now`.
fn next_ring(at: i64, days: u8, now: i64) -> i64 {
    let today = now.div_euclid(DAY);
    let fits = |day: i64| days == 0 || days >> sys::weekday(day) & 1 == 1;
    (0..=7).map(|n| today + n).filter(|d| fits(*d)).map(|d| d * DAY + at * 60).find(|t| *t > now).unwrap_or(now + DAY)
}

pub fn next(all: &[Alarm]) -> Option<&Alarm> {
    all.iter().filter(|a| a.on).min_by_key(|a| a.next)
}

/// The alarm whose time has come, already set for its next day; `true` if it is too late to ring.
pub fn take_due(all: &mut [Alarm], now: i64) -> Option<(Alarm, bool)> {
    let a = all.iter_mut().filter(|a| a.on && a.next <= now).min_by_key(|a| a.next)?;
    let was = a.clone();
    a.rang(now);
    let late = now - was.next > LATE;
    Some((was, late))
}

/// Rings again in a while.
pub fn snooze(all: &mut [Alarm], id: u64, now: i64) {
    if let Some(a) = all.iter_mut().find(|a| a.id == id) {
        (a.on, a.next) = (true, now + SNOOZE_MIN * 60);
    }
}

pub fn path() -> PathBuf {
    crate::log::dir().join("alarms.txt")
}

/// None if they cannot be read right now.
pub fn load(path: &Path) -> Option<Vec<Alarm>> {
    disk::read(path).map(|text| text.lines().filter_map(from_line).collect())
}

/// Changes the alarms on the disk, where the other may have changed them since; `all` gets what is there then.
/// `other`: window class of the one to be told.
pub fn change<T>(path: &Path, all: &mut Vec<Alarm>, other: PCWSTR, f: impl FnOnce(&mut Vec<Alarm>) -> T) -> T {
    let turn = disk::Turn::wait();
    if let Some(now) = load(path) {
        *all = now;
    }
    let old = all.clone();
    let done = f(all);
    let changed = *all != old && disk::write(path, &all.iter().map(to_line).collect::<String>());
    drop(turn);
    for h in own::windows_of(other).filter(|_| changed) {
        unsafe {
            let _ = PostMessageW(Some(h), WM_ALARMS, WPARAM(0), LPARAM(0));
        }
    }
    done
}

fn to_line(a: &Alarm) -> String {
    format!("{}\t{}\t{}\t{}\t{}\t{}\n", a.id, a.at, a.days, a.on as u8, a.next, a.name.replace(['\t', '\n', '\r'], " "))
}

fn from_line(line: &str) -> Option<Alarm> {
    let mut p = line.splitn(6, '\t');
    let mut number = || p.next()?.parse::<i64>().ok();
    let (id, at, days, on, next) = (number()?, number()?, number()?, number()?, number()?);
    Some(Alarm { id: id as u64, at: at.clamp(0, 1439), days: days as u8 & 127, on: on == 1, next, name: p.next().unwrap_or("").into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16 December 2026, a Wednesday, 14:00.
    const NOW: i64 = 20_803 * DAY + 14 * 3600;

    fn alarm(at: i64, days: u8) -> Alarm {
        let mut a = Alarm { id: 7, at, days, on: false, next: 0, name: "İlaç".into() };
        a.set(NOW);
        a
    }

    #[test]
    fn the_next_ring_is_the_first_chosen_day() {
        let day = |at, days| (alarm(at, days).next - at * 60) / DAY - 20_803;
        assert_eq!((day(15 * 60, 0), day(14 * 60, 0), day(7 * 60, 0)), (0, 1, 1));
        // Wednesdays only: today if there is time, otherwise in a week.
        assert_eq!((day(15 * 60, 4), day(7 * 60, 4)), (0, 7));
        // Mondays and Fridays.
        assert_eq!(day(7 * 60, 0b10001), 2);
    }

    #[test]
    fn it_rings_once_or_every_chosen_day() {
        let mut all = [alarm(15 * 60, 0), alarm(15 * 60 + 1, 127)];
        assert_eq!(take_due(&mut all, NOW), None);
        let (first, late) = take_due(&mut all, NOW + 3600).unwrap();
        assert!(first.days == 0 && !late && !all[0].on);
        assert!(take_due(&mut all, NOW + 3600).is_none());
        // The computer slept through the other one.
        let (second, late) = take_due(&mut all, NOW + 3 * 3600).unwrap();
        assert!(second.days == 127 && late && all[1].on && all[1].next == second.next + DAY);
        assert_eq!(next(&all).unwrap().days, 127);
        snooze(&mut all, 7, NOW);
        assert!(all[0].on && all[0].next == NOW + 300);
    }

    /// The clock and the perch each hold the list in memory; neither may undo what the other has done.
    #[test]
    fn a_change_keeps_what_the_other_did() {
        let path = std::env::temp_dir().join(format!("winperch-alarms-two-{}.txt", std::process::id()));
        let nobody = windows::core::w!("WinPerch.Nobody");
        let (mut clock, mut perch) = (Vec::new(), Vec::new());
        change(&path, &mut clock, nobody, |all| all.push(alarm(15 * 60, 0)));
        assert_eq!(change(&path, &mut perch, nobody, |all| take_due(all, NOW + 3600)).map(|r| r.0.at), Some(15 * 60));
        // The clock has not heard yet that it rang.
        change(&path, &mut clock, nobody, |all| all.push(Alarm { id: 8, ..alarm(16 * 60, 0) }));
        assert_eq!(load(&path).unwrap().iter().map(|a| (a.id, a.on)).collect::<Vec<_>>(), [(7, false), (8, true)]);
        assert_eq!(load(&path).unwrap(), clock);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_line_comes_back_as_it_was() {
        let mut a = alarm(450, 31);
        assert_eq!(from_line(to_line(&a).trim_end_matches('\n')), Some(a.clone()));
        a.name = "a\tb".into();
        assert_eq!(from_line(to_line(&a).trim_end_matches('\n')).unwrap().name, "a b");
        assert_eq!(from_line("broken"), None);
    }
}
