//! Small chores with Windows: language, time, battery, theme, autostart, opening things.

use crate::options::{self, Opt};
use crate::{disk, i18n};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

pub fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    clock_text(t.wHour as u32, t.wMinute as u32, None, options::on(Opt::Clock12))
}

/// Clock of the closed perch; with seconds if chosen.
pub fn perch_clock() -> String {
    let t = unsafe { GetLocalTime() };
    clock_text(t.wHour as u32, t.wMinute as u32, options::on(Opt::Seconds).then_some(t.wSecond as u32), options::on(Opt::Clock12))
}

/// A minute of the day, written the way the clock is.
pub fn time_text(minute: i64) -> String {
    clock_text(minute as u32 / 60, minute as u32 % 60, None, options::on(Opt::Clock12))
}

fn clock_text(h: u32, m: u32, s: Option<u32>, twelve: bool) -> String {
    let s = s.map_or(String::new(), |s| format!(":{s:02}"));
    if twelve {
        let half = if h < 12 { i18n::t("sys.am") } else { i18n::t("sys.pm") };
        format!("{}:{m:02}{s} {half}", (h + 11) % 12 + 1)
    } else {
        format!("{h:02}:{m:02}{s}")
    }
}

/// Local time, seconds since 1970.
pub fn now() -> i64 {
    let t = unsafe { GetLocalTime() };
    days(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * 86_400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64
}

/// How fast are animations?
pub fn tempo() -> f32 {
    if options::get(Opt::Motion) == 1 { 1.7 } else { 1.0 }
}

/// Is there motion? It may be turned off in Windows accessibility settings or in ours.
pub fn animated() -> bool {
    if options::get(Opt::Motion) == 2 {
        return false;
    }
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on = windows::core::BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()) };
    on.as_bool()
}

/// Days since 1970 in the Gregorian calendar (March-based year method).
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let in_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + in_year - 719_468
}

pub fn date_of(seconds: i64) -> String {
    let (_, m, d) = split_day(seconds.div_euclid(86_400));
    date_text(d, m as usize)
}

/// Year, month and day of month of a day counted since 1970.
pub fn split_day(day: i64) -> (i64, i64, i64) {
    let mut y = 1970 + day.div_euclid(366);
    while days(y + 1, 1, 1) <= day {
        y += 1;
    }
    let m = (1..=12).rev().find(|m| days(y, *m, 1) <= day).unwrap_or(1);
    (y, m, day - days(y, m, 1) + 1)
}

/// Day of the week; Monday is 0.
pub fn weekday(day: i64) -> i64 {
    // 1 January 1970 was a Thursday.
    (day + 3).rem_euclid(7)
}

/// First day of the week, from the Windows region setting.
pub fn first_weekday() -> i64 {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
    let mut buf = [0u16; 4];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut buf)) };
    (buf[0] as i64 - '0' as i64).clamp(0, 6)
}

/// How numbers are written, from the Windows region setting.
pub fn number_marks() -> crate::calc::Marks {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL};
    let mut buf = [0u16; 4];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SDECIMAL, Some(&mut buf)) };
    if buf[0] == ',' as u16 { crate::calc::COMMA } else { crate::calc::POINT }
}

/// Short name of the day, Monday being 0.
pub fn weekday_name(i: i64) -> &'static str {
    const KEYS: [&str; 7] = ["sys.weekday.mon", "sys.weekday.tue", "sys.weekday.wed", "sys.weekday.thu", "sys.weekday.fri", "sys.weekday.sat", "sys.weekday.sun"];
    i18n::t(KEYS[i.rem_euclid(7) as usize])
}

pub fn month_name(m: i64) -> &'static str {
    const KEYS: [&str; 12] = [
        "sys.month.january", "sys.month.february", "sys.month.march", "sys.month.april", "sys.month.may", "sys.month.june",
        "sys.month.july", "sys.month.august", "sys.month.september", "sys.month.october", "sys.month.november", "sys.month.december",
    ];
    i18n::t(KEYS[(m - 1).clamp(0, 11) as usize])
}

/// Short date from the Windows region setting: "16.12.2026".
pub fn short_date() -> String {
    use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx};
    let mut buf = [0u16; 40];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, PCWSTR::null(), Some(&mut buf), PCWSTR::null()) };
    String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])
}

pub fn date() -> String {
    let t = unsafe { GetLocalTime() };
    date_text(t.wDay as i64, t.wMonth as usize)
}

/// Day on the closed perch: "17 Ara Per".
pub fn day() -> String {
    let name = weekday_name(unsafe { GetLocalTime() }.wDayOfWeek as i64 - 1);
    i18n::tf("sys.day_and_date", &[("day", &name), ("date", &date())])
}

fn date_text(day: i64, month: usize) -> String {
    const KEYS: [&str; 12] = [
        "sys.month_short.jan", "sys.month_short.feb", "sys.month_short.mar", "sys.month_short.apr", "sys.month_short.may", "sys.month_short.jun",
        "sys.month_short.jul", "sys.month_short.aug", "sys.month_short.sep", "sys.month_short.oct", "sys.month_short.nov", "sys.month_short.dec",
    ];
    format!("{day} {}", i18n::t(KEYS[month.clamp(1, 12) - 1]))
}


pub fn ms_to_next_second() -> u32 {
    1000 - unsafe { GetLocalTime() }.wMilliseconds.min(999) as u32 + 10
}

pub fn ms_to_next_minute() -> u32 {
    let t = unsafe { GetLocalTime() };
    60_000 - (t.wSecond as u32 * 1000 + t.wMilliseconds as u32).min(59_999) + 20
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Battery {
    pub percent: u8,
    pub plugged: bool,
}

/// None on a computer without a battery.
pub fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some(Battery { percent: s.BatteryLifePercent, plugged: s.ACLineStatus == 1 })
}

pub fn settings_path() -> PathBuf {
    crate::log::dir().join("settings.txt")
}

/// All lines of the settings file; what they were last if it cannot be read right now.
fn settings() -> String {
    static LAST: Mutex<String> = Mutex::new(String::new());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(now) = disk::read(&settings_path()) {
        *last = now;
    }
    last.clone()
}

/// On/off setting; each line in the file is the name of a setting that is on.
pub fn setting(name: &str) -> bool {
    settings().lines().any(|l| l == name)
}

pub fn set_setting(name: &str, on: bool) {
    disk::change(&settings_path(), |old| {
        let lines = old.lines().filter(|l| *l != name);
        lines.chain(on.then_some(name)).collect::<Vec<_>>().join("\n")
    });
}

/// A `name=number` line.
pub fn number(name: &str) -> Option<u32> {
    text(name)?.trim().parse().ok()
}

/// A `name=text` line.
pub fn text(name: &str) -> Option<String> {
    settings().lines().find_map(|l| Some(l.strip_prefix(name)?.strip_prefix('=')?.to_string()))
}

pub fn set_number(name: &str, v: u32) {
    set_text(name, &v.to_string());
}

/// `v` must be a single line.
pub fn set_text(name: &str, v: &str) {
    let line = format!("{name}={v}");
    disk::change(&settings_path(), |old| {
        let lines = old.lines().filter(|l| l.split('=').next() != Some(name));
        lines.chain([line.as_str()]).collect::<Vec<_>>().join("\n")
    });
}

/// Settings whose name begins with `old` go on under `new`; one already there under the new name wins.
pub fn rename_settings(old: &str, new: &str) {
    disk::change(&settings_path(), |all| renamed(all, old, new));
}

fn renamed(all: &str, old: &str, new: &str) -> String {
    let name = |l: &str| l.split('=').next().unwrap_or_default().to_string();
    let there: Vec<String> = all.lines().map(name).collect();
    let line = |l: &str| match l.strip_prefix(old) {
        Some(rest) => Some(format!("{new}{rest}")).filter(|l| !there.contains(&name(l))),
        None => Some(l.to_string()),
    };
    all.lines().filter_map(line).collect::<Vec<_>>().join("\n")
}

const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

pub fn dark_mode() -> bool {
    let (mut v, mut size) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, THEME, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut size));
    }
    v == 0
}

/// The Windows "transparency effects" setting.
pub fn transparency() -> bool {
    let (mut v, mut size) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, THEME, w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut size));
    }
    v != 0
}

/// Accent colour chosen in Windows, in the shade Windows itself draws on a light or dark background.
pub fn windows_accent(light: bool) -> Option<[f32; 3]> {
    // From lightest to darkest: three light shades, the colour itself, three dark ones. Red, green, blue, unused.
    let shades = crate::reg::bytes(&windows::core::HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"), w!("AccentPalette"));
    if let Some(c) = shades.as_deref().and_then(|b| b.get(if light { 16..19 } else { 4..7 })) {
        return Some([c[0], c[1], c[2]].map(|v| v as f32 / 255.0));
    }
    let (mut v, mut size) = (0u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\DWM");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AccentColor"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut size)) }.ok().ok()?;
    // 0xAABBGGRR
    Some([v, v >> 8, v >> 16].map(|c| (c & 255) as f32 / 255.0))
}

/// File of the desktop wallpaper; None for a solid colour.
pub fn wallpaper() -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()? };
    let n = path.iter().position(|c| *c == 0)?;
    let file = PathBuf::from(String::from_utf16_lossy(&path[..n]));
    if n == 0 || file.is_file() {
        return (n > 0).then_some(file);
    }
    // If the original image was deleted, the copy Windows keeps is used.
    let kept = std::path::Path::new(&std::env::var_os("APPDATA")?).join("Microsoft\\Windows\\Themes\\TranscodedWallpaper");
    kept.is_file().then_some(kept)
}

pub fn set_dark_mode(on: bool) {
    let light = !on as u32;
    unsafe {
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, THEME, name, REG_DWORD.0, Some(&light as *const _ as _), 4);
        }
        // Does not wait for a reply: a frozen window must not stall the perch.
        let area = w!("ImmersiveColorSet");
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(area.0 as isize));
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("WinPerch"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("WinPerch"));
        } else if let Ok(exe) = std::env::current_exe() {
            let text: Vec<u16> = format!("\"{}\"\0", exe.display()).encode_utf16().collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("WinPerch"), REG_SZ.0, Some(text.as_ptr() as _), text.len() as u32 * 2);
        }
    }
}

pub fn windows_dir() -> String {
    std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())
}

/// Runs a program with options. It starts in the user's folder, as from Windows' Run box.
pub fn run(file: String, options: String, admin: bool) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let verb = if admin { w!("runas") } else { PCWSTR::null() };
        let home = HSTRING::from(std::env::var("USERPROFILE").unwrap_or_default());
        let done = ShellExecuteW(None, verb, &HSTRING::from(&file), &HSTRING::from(&options), &home, SW_SHOWNORMAL);
        if done.0 as usize <= 32 {
            crate::log::line(&format!("could not run (code {}): {file}", done.0 as usize));
        }
    });
}

/// Folder a target starts in: its own if it is a file, as when it is opened there; the user's for anything else.
fn starts_in(target: &str) -> PathBuf {
    let file = Path::new(target);
    match file.parent().filter(|_| file.is_absolute() && file.is_file()) {
        Some(folder) => folder.into(),
        None => std::env::var_os("USERPROFILE").unwrap_or_default().into(),
    }
}

/// Opens with Windows administrator consent.
pub fn open_as_admin(target: String) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let done = ShellExecuteW(None, w!("runas"), &HSTRING::from(&target), None, &HSTRING::from(starts_in(&target).as_os_str()), SW_SHOWNORMAL);
        if done.0 as usize <= 32 {
            crate::log::line(&format!("could not open as administrator (code {}): {target}", done.0 as usize));
        }
    });
}

/// Opens the target; with `reveal`, shows the file in its folder. On its own thread since it can be slow.
pub fn open(target: String, reveal: bool) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let done = if reveal {
            ShellExecuteW(None, None, w!("explorer.exe"), &HSTRING::from(format!("/select,\"{target}\"")), None, SW_SHOWNORMAL)
        } else {
            ShellExecuteW(None, None, &HSTRING::from(&target), None, &HSTRING::from(starts_in(&target).as_os_str()), SW_SHOWNORMAL)
        };
        if done.0 as usize <= 32 {
            crate::log::line(&format!("could not open (code {}): {target}", done.0 as usize));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_starts_in_its_own_folder() {
        let windows = PathBuf::from(windows_dir());
        assert_eq!(starts_in(&windows.join("System32\\cmd.exe").to_string_lossy()), windows.join("System32"));
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        for target in ["shell:AppsFolder\\Chrome", "ms-settings:display", "C:\\no\\such.exe", "explorer.exe", &windows_dir()] {
            assert_eq!(starts_in(target), home, "{target}");
        }
    }

    #[test]
    fn settings_go_on_under_their_new_names() {
        let new = "dock=1\nperch-date=0\nperch-screen:DISPLAY1=1";
        assert_eq!(renamed("dock=1\nisland-date=0\nisland-screen:DISPLAY1=1", "island-", "perch-"), new);
        assert_eq!(renamed("island-date=1\n", "island-", "perch-"), "perch-date=1");
        assert_eq!(renamed("island-date=1\nperch-date=0", "island-", "perch-"), "perch-date=0");
        assert_eq!(renamed(new, "island-", "perch-"), new);
    }

    #[test]
    fn calendar_handles_leap_years() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2026, 12, 16), 20_803);
        assert_eq!((split_day(20_803), split_day(days(2028, 2, 29)), split_day(-1)), ((2026, 12, 16), (2028, 2, 29), (1969, 12, 31)));
        assert_eq!((weekday(20_803), weekday(0)), (2, 3));
        assert_eq!(date_of(days(2028, 2, 29) * 86_400 + 5), i18n::t("sys.29_feb"));
        assert_eq!(date_of(days(2027, 1, 1) * 86_400 - 1), i18n::t("sys.31_dec"));
    }
}
