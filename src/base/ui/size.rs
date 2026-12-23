//! The look the user chose: sizes, transparency, theme and accent colour. The perch and dock read it from
//! separate threads.

use crate::gfx::Color;
use crate::i18n;
use crate::sys;
use crate::{image, window};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub const DOCK: usize = 0;
pub const ICON: usize = 1;
pub const PERCH: usize = 2;
pub const GLASS: usize = 3;
pub const COUNT: usize = 4;

/// (name in the settings file, minimum, maximum)
const ALL: [(&str, u32, u32); COUNT] = [("dock-size", 80, 180), ("icon-size", 80, 130), ("perch-size", 80, 150), ("glass-opacity", 0, 80)];
const FIRST: [u32; COUNT] = [100, 100, 100, 50];
const STEP: f32 = 5.0;

static NOW: [AtomicU32; COUNT] = [AtomicU32::new(100), AtomicU32::new(100), AtomicU32::new(100), AtomicU32::new(50)];

/// Accent colours with their dark and light theme variants; the first is the default.
pub const ACCENTS: [[Color; 2]; 8] = [
    [Color::hex(0x4CD0DB), Color::hex(0x00737D)],
    [Color::hex(0x5EB1FF), Color::hex(0x0B60C2)],
    [Color::hex(0xB79CFF), Color::hex(0x6D43D0)],
    [Color::hex(0xFF8AC0), Color::hex(0xC2266F)],
    [Color::hex(0xFF8A80), Color::hex(0xC92A22)],
    [Color::hex(0xFFB05C), Color::hex(0xB04C00)],
    [Color::hex(0x6CCB7F), Color::hex(0x14783A)],
    [Color::hex(0xD0D3DA), Color::hex(0x4A4F59)],
];
/// What comes after the fixed colours.
pub const FROM_WINDOWS: usize = ACCENTS.len();
pub const FROM_PICTURE: usize = ACCENTS.len() + 1;
pub const ACCENT_COUNT: usize = ACCENTS.len() + 2;

/// Themes: dark and light backgrounds with a matching accent. The first is Windows' own taskbar and menus, the
/// last one comes from the wallpaper.
const GROUNDS: [([Color; 2], usize); 7] = [
    ([Color::hex(0x202020), Color::hex(0xF3F3F3)], FROM_WINDOWS),
    ([Color::hex(0x000000), Color::hex(0xFFFFFF)], 0),
    ([Color::hex(0x10243A), Color::hex(0xE2F0FD)], 1),
    ([Color::hex(0x12291B), Color::hex(0xE3F6E8)], 6),
    ([Color::hex(0x352118), Color::hex(0xFFEEDF)], 5),
    ([Color::hex(0x35192A), Color::hex(0xFFE8F1)], 3),
    ([Color::hex(0x241B40), Color::hex(0xEFE9FE)], 2),
];
/// Same colours as Windows.
pub const LIKE_WINDOWS: usize = 0;
const SOLID: usize = 1;
const PICTURE: usize = GROUNDS.len();
pub const GROUND_COUNT: usize = GROUNDS.len() + 1;

const ACCENT: &str = "accent";
const GROUND: &str = "theme";
const MOVED: &str = "windows-theme";
static PICKED: AtomicU32 = AtomicU32::new(0);
static THEME: AtomicU32 = AtomicU32::new(0);

/// 0xRRGGBB; `NONE` if unknown.
const NONE: u32 = u32::MAX;
/// Shades for dark and light backgrounds.
static WINDOWS: [AtomicU32; 2] = [AtomicU32::new(NONE), AtomicU32::new(NONE)];
static PICTURE_COLOR: AtomicU32 = AtomicU32::new(NONE);

fn pack(c: Option<[f32; 3]>) -> u32 {
    c.map_or(NONE, |c| c.iter().fold(0, |v, c| v << 8 | (c.clamp(0.0, 1.0) * 255.0).round() as u32))
}

fn kept(of: &AtomicU32) -> Option<Color> {
    Some(of.load(Relaxed)).filter(|v| *v != NONE).map(Color::hex)
}

pub fn accent() -> usize {
    PICKED.load(Relaxed) as usize
}

pub fn ground() -> usize {
    THEME.load(Relaxed) as usize
}

/// The theme's background.
pub fn surface(i: usize, light: bool) -> Color {
    match (i, kept(&PICTURE_COLOR)) {
        (PICTURE, Some(c)) if light => Color::hex(0xFFFFFF).mix(calm(c, true), 0.13),
        (PICTURE, Some(c)) => {
            // Keeps the hue, darkens enough for text to be readable.
            let top = c.0.max(c.1).max(c.2).max(0.01);
            Color(c.0 / top, c.1 / top, c.2 / top, 1.0).mix(Color::hex(0x808080), 0.4).mix(Color::hex(0x000000), 0.79)
        }
        _ => GROUNDS.get(i).unwrap_or(&GROUNDS[0]).0[light as usize],
    }
}

/// Calms an outside colour to match the built-in accents: hue kept, saturation limited. On a light background
/// a colour this calm looks grey, so more is left.
pub fn calm(c: Color, light: bool) -> Color {
    let most = if light { 0.85 } else { 0.6 };
    let (top, low) = (c.0.max(c.1).max(c.2), c.0.min(c.1).min(c.2));
    let full = if top > 0.0 { (top - low) / top } else { 0.0 };
    if full <= most {
        return c;
    }
    let pull = |v: f32| top - (top - v) * most / full;
    Color(pull(c.0), pull(c.1), pull(c.2), c.3)
}

/// Accent colour as readable on the `on` background.
pub fn accent_on(i: usize, on: Color, light: bool) -> Color {
    let c = match i {
        // If it cannot be read, the blue Windows comes with.
        FROM_WINDOWS => kept(&WINDOWS[light as usize]).or(Some(Color::hex(if light { 0x0067C0 } else { 0x4CC2FF }))),
        FROM_PICTURE => kept(&PICTURE_COLOR).map(|c| calm(c, light)),
        _ => None,
    };
    c.unwrap_or(ACCENTS[if i < ACCENTS.len() { i } else { 0 }][light as usize]).readable_on(on, light)
}

/// The theme's own accent.
pub fn match_of(ground: usize) -> usize {
    GROUNDS.get(ground).map_or(FROM_PICTURE, |g| g.1)
}

/// Changes only in memory.
pub fn wear(ground: usize, accent: usize) {
    THEME.store(ground as u32, Relaxed);
    PICKED.store(accent as u32, Relaxed);
}

pub fn set_accent(i: usize) {
    wear(ground(), i);
    sys::set_number(ACCENT, i as u32);
    follow(false);
}

/// A theme comes with its own accent. Black/white start flat; with the slider they become glass too.
pub fn set_ground(i: usize) {
    let glass = glass_for(ground(), i, percent(GLASS));
    if NOW[GLASS].swap(glass, Relaxed) != glass {
        sys::set_number(ALL[GLASS].0, glass);
    }
    wear(i, match_of(i));
    sys::set_number(GROUND, i as u32);
    sys::set_number(ACCENT, accent() as u32);
    follow(false);
}

fn glass_for(old: usize, new: usize, glass: u32) -> u32 {
    match (old == SOLID, new == SOLID) {
        (false, true) => 0,
        (true, false) if glass == 0 => FIRST[GLASS],
        _ => glass,
    }
}

/// Looks again at the Windows colour and wallpaper; the image is read on its own thread. `all`: the settings
/// page is open, unused colours are shown too.
pub fn follow(all: bool) {
    let new = [false, true].map(|light| pack(sys::windows_accent(light)));
    // Both are stored before either is compared.
    let old = [0, 1].map(|i| WINDOWS[i].swap(new[i], Relaxed));
    if old != new {
        repaint();
    }
    if !all && ground() != PICTURE && accent() != FROM_PICTURE {
        return;
    }
    type Seen = Option<(std::path::PathBuf, Option<std::time::SystemTime>)>;
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let now: Seen = sys::wallpaper().map(|p| (p.clone(), p.metadata().and_then(|m| m.modified()).ok()));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.as_ref() == Some(&now) {
        return;
    }
    *seen = Some(now.clone());
    std::thread::spawn(move || {
        let color = now.and_then(|(path, _)| picture_color(&path));
        PICTURE_COLOR.store(pack(color), Relaxed);
        repaint();
    });
}

fn picture_color(path: &std::path::Path) -> Option<[f32; 3]> {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let bytes = std::fs::read(path).ok()?;
    image::vivid(&*image::decode_square(&bytes, 96).ok()?)
}

#[cfg(test)]
pub fn pretend_picture(rgb: u32) {
    PICTURE_COLOR.store(rgb, Relaxed);
}

fn repaint() {
    for class in [crate::perch::CLASS, crate::dock::CLASS] {
        window::tell(class, window::WM_SIZES, 2);
    }
}

pub fn ground_name(i: usize, light: bool) -> &'static str {
    [
        "Windows",
        if light { i18n::t("size.white") } else { i18n::t("size.black") },
        i18n::t("size.ocean"),
        i18n::t("size.forest"),
        i18n::t("size.sunset"),
        i18n::t("size.rose"),
        i18n::t("size.violet"),
        i18n::t("size.wallpaper"),
    ][i]
}

pub fn accent_name(i: usize) -> &'static str {
    [
        i18n::t("size.cyan"),
        i18n::t("size.blue"),
        i18n::t("size.purple"),
        i18n::t("size.pink"),
        i18n::t("size.red"),
        i18n::t("size.orange"),
        i18n::t("size.green"),
        i18n::t("size.grey"),
        "Windows",
        i18n::t("size.wallpaper"),
    ][i]
}

pub fn name(i: usize) -> &'static str {
    [i18n::t("size.dock_size"), i18n::t("size.dock_icons"), i18n::t("size.perch_size"), i18n::t("size.transparency")][i]
}

pub fn percent(i: usize) -> u32 {
    NOW[i].load(Relaxed)
}

pub fn factor(i: usize) -> f32 {
    percent(i) as f32 / 100.0
}

/// Position on the slider, 0..1.
pub fn part(i: usize, percent: u32) -> f32 {
    let (_, low, high) = ALL[i];
    (percent.clamp(low, high) - low) as f32 / (high - low) as f32
}

/// Percentage from the slider position, in 5% steps.
fn at(i: usize, part: f32) -> u32 {
    let (_, low, high) = ALL[i];
    (((low as f32 + part.clamp(0.0, 1.0) * (high - low) as f32) / STEP).round() * STEP) as u32
}

/// True if the value changed.
pub fn slide(i: usize, part: f32) -> bool {
    let new = at(i, part);
    NOW[i].swap(new, Relaxed) != new
}

pub fn load() {
    for (i, (name, low, high)) in ALL.into_iter().enumerate() {
        NOW[i].store(sys::number(name).unwrap_or(FIRST[i]).clamp(low, high), Relaxed);
    }
    let pick = |name, count| sys::number(name).map(|i| i as usize).filter(|i| *i < count).unwrap_or(0);
    let ground = pick(GROUND, GROUND_COUNT);
    // The first theme was grey glass with a fixed accent before it became Windows' own; moved over once.
    let moved = sys::number(MOVED).is_some();
    let accent = if ground == LIKE_WINDOWS && !moved { FROM_WINDOWS } else { pick(ACCENT, ACCENT_COUNT) };
    wear(ground, accent);
    if !moved {
        sys::set_number(ACCENT, accent as u32);
        sys::set_number(MOVED, 1);
    }
    follow(false);
}

pub fn save() {
    for (i, (name, ..)) in ALL.into_iter().enumerate() {
        sys::set_number(name, percent(i));
    }
}

pub fn reset() {
    NOW.iter().zip(FIRST).for_each(|(n, v)| n.store(v, Relaxed));
    save();
    set_ground(LIKE_WINDOWS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_starts_solid_and_glass_comes_back() {
        assert_eq!(glass_for(0, SOLID, 70), 0);
        assert_eq!(glass_for(SOLID, 2, 0), FIRST[GLASS]);
        assert_eq!(glass_for(SOLID, 2, 30), 30);
        assert_eq!(glass_for(SOLID, SOLID, 30), 30);
        assert_eq!(glass_for(2, 3, 70), 70);
    }

    /// Every wallpaper colour stays readable on its own background and in the built-in themes.
    #[test]
    fn any_colour_stays_readable() {
        for v in [0x000000, 0xFFFFFF, 0x0000FF, 0x00FF00, 0xFF0000, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0x001840, 0x7A5A30] {
            PICTURE_COLOR.store(v, Relaxed);
            for (ground, light) in (0..GROUND_COUNT).flat_map(|g| [(g, false), (g, true)]) {
                let on = surface(ground, light);
                let ink = Color::hex(if light { 0x5D5D5D } else { 0xFFFFFF });
                assert!(ink.contrast(on) >= 4.5, "{v:06X} {ground} {light}");
                for a in 0..ACCENT_COUNT {
                    assert!(accent_on(a, on, light).contrast(on) >= 4.5, "{v:06X} {ground} {a} {light}");
                }
            }
        }
        PICTURE_COLOR.store(NONE, Relaxed);
    }

    /// Reads this computer's wallpaper and accent colour.
    #[test]
    #[ignore = "reads this computer's colours"]
    fn real_colours() {
        let path = sys::wallpaper();
        let t = std::time::Instant::now();
        let c = path.as_deref().and_then(picture_color);
        println!("resim var: {}, renk {:06X}, {} ms; Windows {:06X}", path.is_some(), pack(c), t.elapsed().as_millis(), pack(sys::windows_accent(true)));
        assert!(sys::windows_accent(false).is_some());
    }

    #[test]
    fn slider_and_percent_agree() {
        for (i, (_, low, high)) in ALL.into_iter().enumerate() {
            assert_eq!((at(i, -1.0), at(i, 2.0)), (low, high));
            for p in (low..=high).step_by(STEP as usize) {
                assert_eq!(at(i, part(i, p)), p);
            }
        }
    }
}
