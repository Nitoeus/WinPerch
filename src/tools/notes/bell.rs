//! Times offered for a reminder.

use crate::popup::Row;
use crate::{i18n, tasks};

const HOUR: usize = 21;
const EVENING: usize = 22;
const MORNING: usize = 23;
const OWN: usize = 24;
const OFF: usize = 25;
const DAY: i64 = 86_400;

pub enum Choice {
    At(i64),
    Off,
    /// The user types it.
    Own,
}

/// None if that time has nearly come or passed.
fn time(id: usize, now: i64) -> Option<i64> {
    let today = now - now.rem_euclid(DAY);
    let at = match id {
        HOUR => now + 3600,
        EVENING => today + 18 * 3600,
        MORNING => today + DAY + 9 * 3600,
        _ => return None,
    };
    (at - now >= 600).then_some(at)
}

/// Rows of a menu. `due`: the time already set; `own`: there is a place to type one.
pub fn rows(due: Option<i64>, now: i64, own: bool) -> Vec<Row> {
    let named = [(HOUR, '\u{E823}', i18n::t("tools.notes.in_an_hour")), (EVENING, '\u{E708}', i18n::t("tools.notes.this_evening")), (MORNING, '\u{E706}', i18n::t("tools.notes.tomorrow_morning"))];
    let mut all: Vec<Row> = named.into_iter().filter_map(|(id, icon, name)| time(id, now).map(|at| Row::new(id, icon, name).note(&clock(at)))).collect();
    if own {
        all.push(Row::new(OWN, '\u{E70F}', i18n::t("tools.notes.own_time")));
    }
    if let Some(due) = due {
        all.push(Row::line());
        all.push(Row::new(OFF, '\u{E7ED}', i18n::t("tools.notes.no_reminder")).note(&tasks::label(due, now)));
    }
    all
}

fn clock(at: i64) -> String {
    format!("{:02}:{:02}", at.rem_euclid(DAY) / 3600, at.rem_euclid(3600) / 60)
}

pub fn choice(id: usize, now: i64) -> Option<Choice> {
    match id {
        OFF => Some(Choice::Off),
        OWN => Some(Choice::Own),
        _ => time(id, now).map(Choice::At),
    }
}

/// The time meant by what was typed; only one still to come.
pub fn read(text: &str, now: i64) -> Option<i64> {
    tasks::parse(text, now).due.filter(|d| *d > now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_times_to_come_are_offered() {
        let day = 20_803 * DAY;
        assert_eq!((time(HOUR, day), time(EVENING, day + 10 * 3600), time(MORNING, day + 10 * 3600)), (Some(day + 3600), Some(day + 18 * 3600), Some(day + 33 * 3600)));
        assert!(time(EVENING, day + 17 * 3600 + 3300).is_none() && time(EVENING, day + 20 * 3600).is_none());
        assert_eq!((rows(None, day, false).len(), rows(Some(day + 60), day, true).len(), rows(None, day + 20 * 3600, true).len()), (3, 6, 3));
        assert!(matches!(choice(OFF, day), Some(Choice::Off)) && matches!(choice(OWN, day), Some(Choice::Own)) && choice(0, day).is_none());
        assert_eq!((read("15:00", day + 10 * 3600), read("süt al", day), read("", day)), (Some(day + 15 * 3600), None, None));
    }
}