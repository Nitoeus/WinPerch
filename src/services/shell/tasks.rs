//! To-dos and reminders. Time is read from the text: "çay 5 dk", "yarın 9:30 dişçi".

use crate::search::fold;
use crate::{disk, i18n, sys};
use std::path::PathBuf;

const MIN: i64 = 60;
const HOUR: i64 = 3600;
const DAY: i64 = 86_400;
/// If a day is given without a time.
const MORNING: i64 = 9 * HOUR;
/// If no time is given for today and the morning has passed.
const EVENING: i64 = 18 * HOUR;

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub text: String,
    /// Local time, seconds since 1970.
    pub due: Option<i64>,
    pub done: bool,
    pub rang: bool,
}

pub fn load() -> Vec<Task> {
    lines(&disk::read(&path()).unwrap_or_default())
}

pub fn save(all: &mut Vec<Task>) {
    join_missed(all);
    disk::write(&path(), &all.iter().map(to_line).collect::<String>());
}

/// Tasks that could not be read before join the others. True if they can be by now.
pub fn join_missed(all: &mut Vec<Task>) -> bool {
    let Some(text) = disk::missed(&path()) else { return false };
    all.extend(lines(&text));
    sort(all);
    true
}

fn lines(text: &str) -> Vec<Task> {
    text.lines().filter_map(from_line).collect()
}

pub fn path() -> PathBuf {
    crate::log::dir().join("tasks.txt")
}

fn to_line(t: &Task) -> String {
    let due = t.due.map(|d| d.to_string()).unwrap_or_default();
    format!("{}\t{}\t{due}\t{}\n", t.done as u8, t.rang as u8, t.text)
}

fn from_line(line: &str) -> Option<Task> {
    let mut p = line.splitn(4, '\t');
    let (done, rang, due) = (p.next()? == "1", p.next()? == "1", p.next()?.parse().ok());
    Some(Task { done, rang, due, text: p.next()?.to_string() })
}

/// Upcoming ones first, those without time after, finished ones at the bottom.
pub fn sort(all: &mut [Task]) {
    all.sort_by_key(|t| (t.done, t.due.unwrap_or(i64::MAX)));
}

pub fn next_due(all: &[Task]) -> Option<i64> {
    all.iter().filter(|t| !t.done && !t.rang).filter_map(|t| t.due).min()
}

/// What a word tells about the time.
#[derive(Clone, Copy, PartialEq)]
enum Tells {
    /// Nothing: it stays in the text.
    Nothing,
    /// How long: "5 dk".
    Span,
    /// The day or the hour.
    Point,
}

/// Splits text into task text and time.
pub fn parse(input: &str, now: i64) -> Task {
    let words: Vec<&str> = input.split_whitespace().collect();
    // Suffixes such as "18:30'da" must not break the time.
    let keys: Vec<String> = words.iter().map(|w| fold(w.split(['\'', '’']).next().unwrap_or("")).trim_end_matches([',', '.']).to_string()).collect();
    let key = |i: usize| keys.get(i).map_or("", String::as_str);
    // "9.30" alone may be a price or a version; beside a day it is a time.
    let has_day = (0..keys.len()).any(|i| day_name(key(i), now).is_some() || date(key(i), key(i + 1), now).is_some());
    let mut tells = vec![Tells::Nothing; words.len()];
    let (mut after, mut day, mut clock) = (None, None, None);
    let mut dated = false;
    // "cuma 25 Ara": both name the same day.
    let same = |a: i64, b: i64| (a - b) % 7 == 0;
    let mut i = 0;
    while i < keys.len() {
        let (here, next) = (key(i), key(i + 1));
        let mut took = (0, Tells::Point);
        if let Some(sec) = here.parse::<i64>().ok().filter(|n| (1..10_000).contains(n)).zip(unit(next)).map(|(n, u)| n * u) {
            after = Some(after.unwrap_or(0) + sec);
            took = (2, Tells::Span);
        } else if let Some(sec) = joined_amount(here) {
            after = Some(after.unwrap_or(0) + sec);
            took = (1, Tells::Span);
        } else if let Some((at, n)) = hour(here, next, key(i + 2), has_day || words[i].contains(['\'', '’'])).filter(|_| clock.is_none()) {
            clock = Some(at);
            took.0 = n;
        } else if let Some(d) = date(here, next, now).filter(|d| !dated && day.is_none_or(|n| same(*d, n))) {
            (day, dated) = (Some(d), true);
            took.0 = 2;
        } else if let Some(d) = day_name(here, now).filter(|d| day.is_none_or(|n| dated && same(*d, n))) {
            day.get_or_insert(d);
            took.0 = 1;
        }
        tells[i..i + took.0].fill(took.1);
        i += took.0.max(1);
    }
    // "5 dk sonra", "in 5 min": words tied to the time must not stay in the text.
    let mut tied = false;
    for i in 0..keys.len() {
        let near = |j: usize| tells.get(j) == Some(&Tells::Span);
        if matches!(key(i), "sonra" | "icinde") && i > 0 && near(i - 1) || key(i) == "in" && near(i + 1) {
            (tells[i], tied) = (Tells::Span, true);
        }
    }
    // "3 gün sonra 15:00": both together tell when. Otherwise one of them does and the other is part of the text:
    // "yarın 15:00 1 saat toplantı", "5 dk sonra 18:00 treni".
    let together = day.is_none() && after.is_some_and(|sec| sec % DAY == 0);
    let text = match after {
        Some(_) if together || (day, clock) == (None, None) => Tells::Nothing,
        Some(_) if tied => {
            (day, clock) = (None, None);
            Tells::Point
        }
        _ => {
            after = None;
            Tells::Span
        }
    };
    let today = now - now.rem_euclid(DAY);
    let due = match (after, day, clock) {
        (Some(sec), _, Some(c)) => Some(today + sec + c),
        (Some(sec), _, _) => Some(now + sec),
        (None, Some(0), None) => Some([MORNING, EVENING].into_iter().map(|c| today + c).find(|at| *at > now).unwrap_or(now + HOUR)),
        (None, Some(d), c) => Some(today + d * DAY + c.unwrap_or(MORNING)),
        (None, None, Some(c)) => Some(if today + c > now { today + c } else { today + DAY + c }),
        _ => None,
    };
    let left: Vec<&str> = words.iter().zip(&tells).filter(|(_, t)| matches!(**t, Tells::Nothing) || **t == text).map(|(w, _)| *w).collect();
    let text = if left.is_empty() { i18n::t("shell.tasks.reminder").to_string() } else { left.join(" ") };
    // A past time was written on purpose: it stays overdue in the list and does not ring.
    Task { text, due, done: false, rang: due.is_some_and(|d| d <= now) }
}

fn unit(word: &str) -> Option<i64> {
    match word {
        "sn" | "saniye" | "sec" | "secs" | "second" | "seconds" => Some(1),
        "dk" | "dakika" | "min" | "mins" | "minute" | "minutes" => Some(MIN),
        "sa" | "saat" | "h" | "hour" | "hours" => Some(HOUR),
        "gun" | "day" | "days" => Some(DAY),
        _ => None,
    }
}

/// "5dk", "2saat"
fn joined_amount(word: &str) -> Option<i64> {
    let at = word.find(|c: char| !c.is_ascii_digit())?;
    let n: i64 = word[..at].parse().ok().filter(|n| (1..10_000).contains(n))?;
    unit(&word[at..]).map(|u| n * u)
}

/// The hour these words begin with, and how many of them it takes: "saat 9", "18:30", "5:30 pm", "15.30".
/// `sure`: something else already says that a time is meant.
fn hour(here: &str, next: &str, third: &str, sure: bool) -> Option<(i64, usize)> {
    let half = |w: &str| Some(w.replace('.', "")).filter(|w| matches!(w.as_str(), "am" | "pm"));
    // A word and, if there is one, the half of the day after it.
    let read = |w: &str, after: &str| {
        let with = half(after).and_then(|h| clock_time(&(w.replace('.', ":") + &h)));
        with.map(|t| (t, 2)).or_else(|| Some((clock_time(w)?, 1)))
    };
    if matches!(here, "saat" | "at") {
        let plain = || next.parse::<i64>().ok().filter(|h| (0..24).contains(h)).map(|h| (h * HOUR, 1));
        return read(&next.replace('.', ":"), third).or_else(plain).map(|(t, n)| (t, n + 1));
    }
    read(here, next).or_else(|| {
        let (h, m) = here.split_once('.')?;
        let time = m.len() == 2 && (sure || h.len() == 2) && !measured(next);
        time.then(|| clock_time(&here.replace('.', ":"))).flatten().map(|t| (t, 1))
    })
}

/// Is this what a price or an amount is counted in?
fn measured(word: &str) -> bool {
    const UNITS: [&str; 26] = ["tl", "lira", "kurus", "euro", "eur", "usd", "dolar", "dollar", "dollars", "₺", "€", "$", "kg", "gr", "g", "km", "m", "cm", "mm", "lt", "l", "litre", "ml", "gb", "mb", "%"];
    UNITS.contains(&word)
}

/// "18:30", "6pm", "9:15am"
fn clock_time(word: &str) -> Option<i64> {
    let (body, shift) = match (word.strip_suffix("pm"), word.strip_suffix("am")) {
        (Some(b), _) => (b, Some(12)),
        (_, Some(b)) => (b, Some(0)),
        _ => (word, None),
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h, m.parse::<i64>().ok()?),
        None if shift.is_some() => (body, 0),
        _ => return None,
    };
    let mut h: i64 = h.parse().ok()?;
    if let Some(s) = shift {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + s;
    }
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * HOUR + m * MIN)
}

/// "25 Ara", "3 mart": how many days from today; next year's if passed.
fn date(day: &str, month: &str, now: i64) -> Option<i64> {
    const MONTHS: [[&str; 4]; 12] = [
        ["oca", "ocak", "jan", "january"],
        ["sub", "subat", "feb", "february"],
        ["mar", "mart", "mar", "march"],
        ["nis", "nisan", "apr", "april"],
        ["may", "mayis", "may", "may"],
        ["haz", "haziran", "jun", "june"],
        ["tem", "temmuz", "jul", "july"],
        ["agu", "agustos", "aug", "august"],
        ["eyl", "eylul", "sep", "september"],
        ["eki", "ekim", "oct", "october"],
        ["kas", "kasim", "nov", "november"],
        ["ara", "aralik", "dec", "december"],
    ];
    let m = MONTHS.iter().position(|n| n.contains(&month))? as i64 + 1;
    let d: i64 = day.parse().ok().filter(|d| (1..=31).contains(d))?;
    let today = now.div_euclid(DAY);
    let year = sys::split_day(today).0;
    // For 29 February, looks at most eight years ahead.
    (year..year + 9).map(|y| sys::days(y, m, d)).find(|at| *at >= today && sys::split_day(*at).1 == m).map(|at| at - today)
}

/// How many days from today.
fn day_name(word: &str, now: i64) -> Option<i64> {
    let names = [["pazartesi", "monday"], ["sali", "tuesday"], ["carsamba", "wednesday"], ["persembe", "thursday"], ["cuma", "friday"], ["cumartesi", "saturday"], ["pazar", "sunday"]];
    match word {
        "bugun" | "today" => Some(0),
        "yarin" | "tomorrow" => Some(1),
        _ => {
            let want = names.iter().position(|n| n.contains(&word))? as i64;
            // 1 January 1970 was a Thursday.
            let today = (now.div_euclid(DAY) + 3).rem_euclid(7);
            Some(match (want - today).rem_euclid(7) {
                0 => 7,
                d => d,
            })
        }
    }
}

/// Short form of a time: "5 dk", "18:30", "yarın 09:00", "25 Ara 09:00".
pub fn label(due: i64, now: i64) -> String {
    let left = due - now;
    if (0..HOUR).contains(&left) {
        let n = (left + MIN - 1) / MIN;
        return if left <= MIN { i18n::tf("common.n_sec", &[("n", &left)]) } else { i18n::tf("common.n_min", &[("n", &n)]) };
    }
    let clock = sys::time_text(due.rem_euclid(DAY) / MIN);
    match due.div_euclid(DAY) - now.div_euclid(DAY) {
        0 => clock,
        1 => format!("{} {clock}", i18n::t("shell.tasks.tomorrow")),
        _ => format!("{} {clock}", sys::date_of(due)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wednesday 16 December 2026, 14:00
    const NOW: i64 = 20_803 * DAY + 14 * HOUR;

    fn due(input: &str) -> (String, Option<i64>) {
        let t = parse(input, NOW);
        (t.text, t.due.map(|d| d - (NOW - 14 * HOUR)))
    }

    #[test]
    fn reads_times_out_of_the_text() {
        for (input, text, at) in [
            ("çay 5 dk", "çay", Some(14 * HOUR + 5 * MIN)),
            ("5dk sonra çaya bak", "çaya bak", Some(14 * HOUR + 5 * MIN)),
            ("1 saat 30 dk fırın", "fırın", Some(15 * HOUR + 30 * MIN)),
            ("toplantı 18:30'da", "toplantı", Some(18 * HOUR + 30 * MIN)),
            ("ilaç saat 22", "ilaç", Some(22 * HOUR)),
            ("ilaç 9:00", "ilaç", Some(DAY + 9 * HOUR)),
            ("yarın 9:30 dişçi", "dişçi", Some(DAY + 9 * HOUR + 30 * MIN)),
            ("kira cuma", "kira", Some(2 * DAY + MORNING)),
            ("rapor Çarşamba 10:00", "rapor", Some(7 * DAY + 10 * HOUR)),
            ("fatura 25 Ara", "fatura", Some(9 * DAY + MORNING)),
            ("25 aralık 10:30 uçuş", "uçuş", Some(9 * DAY + 10 * HOUR + 30 * MIN)),
            ("sınav 3 Ocak'ta", "sınav", Some(18 * DAY + MORNING)),
            ("doğum günü 15 ara", "doğum günü", Some(364 * DAY + MORNING)),
            ("call mum 6pm", "call mum", Some(18 * HOUR)),
            ("tea in 5 min", "tea", Some(14 * HOUR + 5 * MIN)),
            ("3 gün sonra 15:00 rapor", "rapor", Some(3 * DAY + 15 * HOUR)),
            ("1 gün 9:00 rapor", "rapor", Some(DAY + 9 * HOUR)),
            ("3 gün sonra rapor", "rapor", Some(3 * DAY + 14 * HOUR)),
            ("cuma 25 Ara fatura", "fatura", Some(9 * DAY + MORNING)),
            ("25 Ara cuma fatura", "fatura", Some(9 * DAY + MORNING)),
            ("salı 25 Ara fatura", "25 Ara fatura", Some(6 * DAY + MORNING)),
            ("süt al 16 Ara", "süt al", Some(EVENING)),
            ("bugün süt al", "süt al", Some(EVENING)),
            // The day and the hour win over how long it takes.
            ("yarın 15:00 1 saat toplantı", "1 saat toplantı", Some(DAY + 15 * HOUR)),
            ("cuma 2 gün izin", "2 gün izin", Some(2 * DAY + MORNING)),
            ("18:00 yemek 30 dk pişsin", "yemek 30 dk pişsin", Some(18 * HOUR)),
            ("5 dk sonra 18:00 treni", "18:00 treni", Some(14 * HOUR + 5 * MIN)),
            // The half of the day in a word of its own, and hours with a dot.
            ("call mum 5:30 pm", "call mum", Some(17 * HOUR + 30 * MIN)),
            ("gym 6 pm", "gym", Some(18 * HOUR)),
            ("tomorrow at 9 a.m. dentist", "dentist", Some(DAY + 9 * HOUR)),
            ("ilaç saat 21.15", "ilaç", Some(21 * HOUR + 15 * MIN)),
            ("yarın 15.30", "", Some(DAY + 15 * HOUR + 30 * MIN)),
            ("9.30 dişçi yarın", "dişçi", Some(DAY + 9 * HOUR + 30 * MIN)),
            ("toplantı 9.30'da", "toplantı", Some(DAY + 9 * HOUR + 30 * MIN)),
            ("toplantı 15.30", "toplantı", Some(15 * HOUR + 30 * MIN)),
        ] {
            let text = if text.is_empty() { i18n::t("shell.tasks.reminder") } else { text };
            assert_eq!(due(input), (text.to_string(), at), "{input}");
        }
    }

    #[test]
    fn today_never_rings_at_once() {
        let at = |input: &str, hour: i64| {
            let now = 20_803 * DAY + hour * HOUR;
            let t = parse(input, now);
            (t.due.unwrap() - 20_803 * DAY, t.rang)
        };
        assert_eq!(at("bugün süt al", 7), (MORNING, false));
        assert_eq!(at("bugün süt al", 9), (EVENING, false));
        assert_eq!(at("bugün süt al", 20), (21 * HOUR, false));
        assert_eq!(at("bugün 10:00 süt al", 14), (10 * HOUR, true));
        assert_eq!(at("bugün 16:00 süt al", 14), (16 * HOUR, false));
    }

    #[test]
    fn plain_text_stays_untouched() {
        for s in ["süt al", "3 ekmek al", "31 şubat şakası", "40 ara", "25:80 filmi izle", "saat tamircisi", "bundan sonra erken yat", "99999999999999999999 dk", "12.50 TL öde", "2.10 sürümünü kur"] {
            assert_eq!(due(s), (s.to_string(), None), "{s}");
        }
    }

    #[test]
    fn survives_saving_and_sorts_by_urgency() {
        let t = |text: &str, due, done| Task { text: text.into(), due, done, rang: false };
        let mut all = vec![t("bitti", Some(1), true), t("zamansız", None, false), t("geç", Some(90), false), t("erken\tsekmeli", Some(5), false)];
        sort(&mut all);
        assert_eq!(all.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["erken\tsekmeli", "geç", "zamansız", "bitti"]);
        assert_eq!(next_due(&all), Some(5));
        let text: String = all.iter().map(to_line).collect();
        assert_eq!(text.lines().filter_map(from_line).collect::<Vec<_>>(), all);
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(label(NOW + 4 * MIN + 10, NOW), i18n::t("shell.tasks.5_min"));
        assert_eq!(label(NOW + 4 * HOUR, NOW), "18:00");
        assert_eq!(label(NOW + DAY, NOW), i18n::t("shell.tasks.tomorrow_14_00"));
        assert_eq!(label(NOW + 9 * DAY, NOW), i18n::t("shell.tasks.25_dec_14_00"));
    }
}
