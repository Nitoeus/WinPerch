//! Cities of the world clock and what time it is there. Windows knows the time zones and their summer times.

use crate::{disk, i18n, sys};
use std::path::Path;
use std::sync::OnceLock;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetSystemTime;
use windows::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation, SystemTimeToTzSpecificLocalTimeEx};

/// Key of the name and the zone as Windows calls it.
pub const CITIES: [(&str, &str); 38] = [
    ("city.amsterdam", "W. Europe Standard Time"),
    ("city.athens", "GTB Standard Time"),
    ("city.auckland", "New Zealand Standard Time"),
    ("city.baku", "Azerbaijan Standard Time"),
    ("city.bangkok", "SE Asia Standard Time"),
    ("city.beijing", "China Standard Time"),
    ("city.berlin", "W. Europe Standard Time"),
    ("city.buenos_aires", "Argentina Standard Time"),
    ("city.cairo", "Egypt Standard Time"),
    ("city.chicago", "Central Standard Time"),
    ("city.delhi", "India Standard Time"),
    ("city.denver", "Mountain Standard Time"),
    ("city.dhaka", "Bangladesh Standard Time"),
    ("city.dubai", "Arabian Standard Time"),
    ("city.hong_kong", "China Standard Time"),
    ("city.istanbul", "Turkey Standard Time"),
    ("city.johannesburg", "South Africa Standard Time"),
    ("city.karachi", "Pakistan Standard Time"),
    ("city.kyiv", "FLE Standard Time"),
    ("city.lagos", "W. Central Africa Standard Time"),
    ("city.london", "GMT Standard Time"),
    ("city.los_angeles", "Pacific Standard Time"),
    ("city.madrid", "Romance Standard Time"),
    ("city.mexico_city", "Central Standard Time (Mexico)"),
    ("city.moscow", "Russian Standard Time"),
    ("city.nairobi", "E. Africa Standard Time"),
    ("city.new_york", "Eastern Standard Time"),
    ("city.paris", "Romance Standard Time"),
    ("city.riyadh", "Arab Standard Time"),
    ("city.rome", "W. Europe Standard Time"),
    ("city.sao_paulo", "E. South America Standard Time"),
    ("city.seoul", "Korea Standard Time"),
    ("city.singapore", "Singapore Standard Time"),
    ("city.sydney", "AUS Eastern Standard Time"),
    ("city.tashkent", "West Asia Standard Time"),
    ("city.tbilisi", "Georgian Standard Time"),
    ("city.tehran", "Iran Standard Time"),
    ("city.tokyo", "Tokyo Standard Time"),
];

/// Shown until the user chooses: London, New York, Tokyo.
const FIRST: [usize; 3] = [20, 26, 37];

pub fn name(city: usize) -> &'static str {
    i18n::t(CITIES[city].0)
}

/// Cities whose name contains the text, in the order of the alphabet.
pub fn found(text: &str) -> Vec<usize> {
    let wanted = crate::search::fold(text.trim());
    let mut all: Vec<(String, usize)> = (0..CITIES.len()).map(|i| (crate::search::fold(name(i)), i)).filter(|(n, _)| n.contains(&wanted)).collect();
    all.sort();
    all.into_iter().map(|a| a.1).collect()
}

pub fn load(path: &Path) -> Vec<usize> {
    match disk::read(path) {
        Some(t) if path.exists() => t.lines().filter_map(|l| CITIES.iter().position(|c| c.0 == l)).collect(),
        _ => FIRST.into(),
    }
}

pub fn save(path: &Path, all: &[usize]) {
    disk::write(path, &all.iter().map(|i| format!("{}\n", CITIES[*i].0)).collect::<String>());
}

/// The zones of `CITIES`, in the same order.
fn zones() -> &'static [Option<DYNAMIC_TIME_ZONE_INFORMATION>] {
    static ZONES: OnceLock<Vec<Option<DYNAMIC_TIME_ZONE_INFORMATION>>> = OnceLock::new();
    ZONES.get_or_init(|| {
        let known: Vec<(String, DYNAMIC_TIME_ZONE_INFORMATION)> = (0..)
            .map_while(|i| {
                let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
                (unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } == 0).then_some(z)
            })
            .map(|z| {
                let key = z.TimeZoneKeyName;
                (String::from_utf16_lossy(&key[..key.iter().position(|c| *c == 0).unwrap_or(key.len())]), z)
            })
            .collect();
        CITIES.iter().map(|(_, zone)| known.iter().find(|k| k.0 == *zone).map(|k| k.1)).collect()
    })
}

/// Seconds since 1970 on the clocks of a zone; None: here.
fn there(zone: Option<&DYNAMIC_TIME_ZONE_INFORMATION>, utc: &SYSTEMTIME) -> Option<i64> {
    let mut t = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(zone.map(|z| z as *const _), utc, &mut t) }.ok()?;
    Some(sys::days(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * 86_400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60)
}

pub struct Now {
    /// Minute of the day there.
    pub at: i64,
    /// Such as "Tomorrow · 6 h ahead".
    pub note: String,
}

/// None if this Windows does not know the zone.
pub fn now(city: usize) -> Option<Now> {
    let utc = unsafe { GetSystemTime() };
    let (here, there) = (there(None, &utc)?, there(Some(zones()[city].as_ref()?), &utc)?);
    Some(Now { at: there.rem_euclid(86_400) / 60, note: note(here, there) })
}

fn note(here: i64, there: i64) -> String {
    let day = match there.div_euclid(86_400) - here.div_euclid(86_400) {
        0 => i18n::t("tools.clock.today"),
        d if d > 0 => i18n::t("tools.clock.tomorrow"),
        _ => i18n::t("tools.clock.yesterday"),
    };
    let apart = (there - here) / 60;
    let more = match apart {
        0 => i18n::t("tools.clock.same_time").into(),
        a if a > 0 => i18n::tf("tools.clock.ahead", &[("time", &span(a))]),
        a => i18n::tf("tools.clock.behind", &[("time", &span(-a))]),
    };
    format!("{day} · {more}")
}

/// "7 h 20 min"
pub fn span(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    let (hours, rest) = (i18n::tf("tools.clock.n_hours", &[("n", &h)]), i18n::tf("common.n_min", &[("n", &m)]));
    match (h, m) {
        (0, _) => rest,
        (_, 0) => hours,
        _ => format!("{hours} {rest}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_knows_every_zone_and_its_summer_time() {
        for (i, c) in CITIES.iter().enumerate() {
            assert!(zones()[i].is_some() && now(i).is_some(), "{c:?}");
        }
        let at = |key: &str, month: u16| {
            let i = CITIES.iter().position(|c| c.0 == key).unwrap();
            let utc = SYSTEMTIME { wYear: 2026, wMonth: month, wDay: 10, wHour: 12, ..Default::default() };
            there(zones()[i].as_ref(), &utc).unwrap().rem_euclid(86_400) / 60
        };
        assert_eq!((at("city.istanbul", 1), at("city.istanbul", 7)), (15 * 60, 15 * 60));
        assert_eq!((at("city.london", 1), at("city.london", 7)), (12 * 60, 13 * 60));
        assert_eq!((at("city.new_york", 1), at("city.delhi", 1)), (7 * 60, 17 * 60 + 30));
        assert_eq!(FIRST.map(|i| CITIES[i].0), ["city.london", "city.new_york", "city.tokyo"]);
    }
}
