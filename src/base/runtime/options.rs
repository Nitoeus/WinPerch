//! Small options: each is a `name=number` line in the settings file and a single number in memory.
//!
//! To add one: its name in `Opt`, its row in `ALL`; to show it on the settings page, a row there.

use crate::sys;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opt {
    /// Day, seconds and playing music on the closed perch.
    Day,
    Seconds,
    Music,
    /// How the perch opens: fast, normal, slow, only on click.
    Open,
    /// Perch over a maximised window: line, perch, hidden.
    Big,
    /// The perch's first page: music, last opened.
    First,
    /// Bubbles.
    SayVolume,
    SayTrack,
    SayNotes,
    SayCaps,
    SayRadio,
    SayPower,
    /// How long bubbles stay: short, normal, long.
    SayTime,
    /// Dock: magnify under the cursor (none, light, strong), preview, notification counts, names.
    Growth,
    Preview,
    Badges,
    Names,
    /// Virtual desktops on the dock.
    Desktops,
    /// Button on the dock for the programs that come with WinPerch.
    Tools,
    /// Button on the dock for quick settings.
    Quick,
    /// Bars on the dock that move with the sound.
    Wave,
    /// Their height, width, density, pace, colour (accent, rainbow, plain, own), solidity and whether deep notes stand in
    /// the middle.
    WaveHeight,
    WaveWidth,
    WaveDensity,
    WavePace,
    WaveColor,
    WaveSolid,
    WaveMiddle,
    /// The Win key opens our menu.
    WinKey,
    /// Print Screen, Win+Print Screen and Win+Shift+S take our screenshot.
    ShotKeys,
    /// 12-hour clock.
    Clock12,
    /// Exchange rates may be downloaded.
    Rates,
    /// Animation: normal, fast, none.
    Motion,
    /// Interface language: Windows', English, Turkish (see `i18n`).
    Language,
}

/// State of `Opt::WaveColor` with a colour the user picked.
pub const OWN_BARS: u32 = 3;

/// (option, name in the settings file, how many states, first state)
const ALL: [(Opt, &str, u32, u32); 34] = [
    (Opt::Day, "perch-date", 2, 1),
    (Opt::Seconds, "perch-seconds", 2, 0),
    (Opt::Music, "perch-music", 2, 1),
    (Opt::Open, "perch-open", 4, 1),
    (Opt::Big, "perch-maximised", 3, 0),
    (Opt::First, "perch-first-page", 2, 0),
    (Opt::SayVolume, "popup-volume", 2, 1),
    (Opt::SayTrack, "popup-track", 2, 1),
    (Opt::SayNotes, "popup-notifications", 2, 1),
    (Opt::SayCaps, "popup-caps", 2, 1),
    (Opt::SayRadio, "popup-radio", 2, 1),
    (Opt::SayPower, "popup-battery", 2, 1),
    (Opt::SayTime, "popup-duration", 3, 1),
    (Opt::Growth, "dock-growth", 3, 1),
    (Opt::Preview, "dock-preview", 2, 1),
    (Opt::Badges, "dock-badges", 2, 1),
    (Opt::Names, "dock-names", 2, 1),
    (Opt::Desktops, "dock-desktops", 2, 1),
    (Opt::Tools, "dock-apps", 2, 1),
    (Opt::Quick, "dock-quick-settings", 2, 1),
    (Opt::Wave, "dock-sound-bars", 2, 0),
    (Opt::WaveHeight, "sound-bars-height", 3, 1),
    (Opt::WaveWidth, "sound-bars-width", 3, 1),
    (Opt::WaveDensity, "sound-bars-density", 3, 1),
    (Opt::WavePace, "sound-bars-pace", 3, 1),
    (Opt::WaveColor, "sound-bars-colour", 4, 0),
    (Opt::WaveSolid, "sound-bars-solid", 3, 1),
    (Opt::WaveMiddle, "sound-bars-middle", 2, 1),
    (Opt::WinKey, "win-key", 2, 1),
    (Opt::ShotKeys, "screenshot-keys", 2, 1),
    (Opt::Clock12, "clock-12", 2, 0),
    (Opt::Rates, "exchange-rates", 2, 1),
    (Opt::Motion, "animation", 3, 0),
    (Opt::Language, "language", 3, 0),
];

static NOW: [AtomicU32; ALL.len()] = {
    let mut all = [const { AtomicU32::new(0) }; ALL.len()];
    let mut i = 0;
    while i < ALL.len() {
        all[i] = AtomicU32::new(ALL[i].3);
        i += 1;
    }
    all
};

pub fn load() {
    for (i, (_, name, count, first)) in ALL.into_iter().enumerate() {
        NOW[i].store(sys::number(name).filter(|v| *v < count).unwrap_or(first), Relaxed);
    }
}

/// As another process may have set it since.
pub fn reread(o: Opt) -> u32 {
    let (_, name, count, first) = ALL[o as usize];
    let v = sys::number(name).filter(|v| *v < count).unwrap_or(first);
    NOW[o as usize].store(v, Relaxed);
    v
}

pub fn get(o: Opt) -> u32 {
    NOW[o as usize].load(Relaxed)
}

pub fn on(o: Opt) -> bool {
    get(o) != 0
}

pub fn set(o: Opt, v: u32) {
    let (_, name, count, _) = ALL[o as usize];
    let v = v.min(count - 1);
    NOW[o as usize].store(v, Relaxed);
    sys::set_number(name, v);
}

/// For pictures in tests: changes nothing in the settings file.
#[cfg(test)]
pub fn wear(o: Opt, v: u32) {
    NOW[o as usize].store(v, Relaxed);
}

/// Resets everything to its first state but the language, and the internet: turned off, it stays off.
pub fn reset() {
    for (o, _, _, first) in ALL {
        if !matches!(o, Opt::Language | Opt::Rates) && get(o) != first {
            set(o, first);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_follows_the_enum_and_names_are_unique() {
        for (i, (o, name, count, first)) in ALL.into_iter().enumerate() {
            assert_eq!(o as usize, i, "{name}");
            assert!(first < count && count >= 2, "{name}");
            assert_eq!(ALL.iter().filter(|a| a.1 == name).count(), 1, "{name}");
            assert_eq!(get(o), first);
        }
    }
}
