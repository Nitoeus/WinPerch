//! Docks of other screens: each is a window on its own thread. They get app, sound and network info from the
//! main dock; no second service doing the same job is started.

use crate::dock::{Dock, keep};
use crate::service::{News, Outbox};
use crate::{apps, audio, badges, brightness, desks, notes, radios, sys, taskbar, wifi, window};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

const CLASS: PCWSTR = w!("WinPerch.SideDock");
/// When on, the dock is only on the main screen (old setting; newer versions keep `ekran:...` per screen).
pub const ONE_SCREEN: &str = "dock-one-screen";
/// When on, each dock shows only the windows on its own screen.
pub const OWN_WINDOWS: &str = "dock-own-windows";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Always on (work area reserved).
    Show = 0,
    /// Auto-hide (opens when the mouse goes to the bottom, windows go full screen).
    Tuck = 1,
    /// WinPerch is off on this screen (side screens only).
    Off = 2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenInfo {
    pub name: String,
    pub main: bool,
    pub rect: (i32, i32, i32, i32),
    pub mode: Mode,
    /// The perch is shown on this screen too.
    pub perch: bool,
}

fn key(screen: &str) -> String {
    format!("dock-screen:{}", screen.trim_start_matches("\\\\.\\"))
}

fn mode_from(saved: Option<u32>, main: bool, one_screen: bool, tuck: bool) -> Mode {
    match saved {
        Some(0) => Mode::Show,
        Some(1) => Mode::Tuck,
        Some(2) if !main => Mode::Off,
        Some(2) => Mode::Show,
        _ if !main && one_screen => Mode::Off,
        _ if tuck => Mode::Tuck,
        _ => Mode::Show,
    }
}

pub fn mode(screen: &str, main: bool) -> Mode {
    mode_from(sys::number(&key(screen)), main, sys::setting(ONE_SCREEN), sys::setting(crate::dock::TUCK))
}

pub fn set_mode(screen: &str, main: bool, m: Mode) {
    let m = if main && m == Mode::Off { Mode::Show } else { m };
    sys::set_number(&key(screen), m as u32);
}

pub fn set_all_tuck(tuck: bool) {
    sys::set_setting(crate::dock::TUCK, tuck);
    let m = if tuck { Mode::Tuck } else { Mode::Show };
    for s in screens() {
        if mode(&s.name, s.main) != Mode::Off {
            set_mode(&s.name, s.main, m);
        }
    }
}

/// Screens, with the numbers shown to the user: main screen first, then left to right.
pub fn sorted() -> Vec<Screen> {
    let mut all = screens();
    all.sort_by_key(|s| (!s.main, s.rect.left, s.rect.top));
    all
}

pub fn list() -> Vec<ScreenInfo> {
    let all = sorted();
    let perch = crate::perch::others::on_screens(&all);
    all.into_iter()
        .zip(perch)
        .map(|(s, perch)| {
            let m = mode(&s.name, s.main);
            ScreenInfo { name: s.name, main: s.main, rect: (s.rect.left, s.rect.top, s.rect.right, s.rect.bottom), mode: m, perch }
        })
        .collect()
}

/// Channels to the main dock's services.
#[derive(Clone)]
pub struct Wires {
    pub apps: Sender<apps::Cmd>,
    pub audio: Sender<audio::Cmd>,
    pub badges: Sender<badges::Cmd>,
    pub radios: Sender<radios::Cmd>,
    pub wifi: Sender<wifi::Cmd>,
    pub notes: Sender<notes::Cmd>,
    pub desks: Sender<desks::Cmd>,
    /// That of the main screen; the docks of other screens have their own.
    pub brightness: Sender<brightness::Cmd>,
}

#[cfg(test)]
impl Wires {
    /// Channels leading to no service.
    pub fn unheard() -> Self {
        fn no<T>() -> Sender<T> {
            std::sync::mpsc::channel().0
        }
        Self { apps: no(), audio: no(), badges: no(), radios: no(), wifi: no(), notes: no(), desks: no(), brightness: no() }
    }
}

struct Side {
    /// Name of the screen: `\\.\DISPLAY2`.
    screen: String,
    /// None until its window opens.
    out: Option<Outbox>,
}

struct Hub {
    open: bool,
    sides: Vec<Side>,
    /// Latest news of each kind; a newly opened dock starts with these.
    last: Vec<News>,
}

static HUB: Mutex<Hub> = Mutex::new(Hub { open: false, sides: Vec::new(), last: Vec::new() });

fn hub() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Screen {
    pub handle: HMONITOR,
    pub name: String,
    pub rect: RECT,
    pub main: bool,
}

pub fn screens() -> Vec<Screen> {
    extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HMONITOR>)).push(m) };
        true.into()
    }
    let mut all: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter()
        .filter_map(|handle| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            unsafe { GetMonitorInfoW(handle, &mut info as *mut _ as *mut MONITORINFO) }.as_bool().then(|| {
                let n = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
                Screen { handle, name: String::from_utf16_lossy(&info.szDevice[..n]), rect: info.monitorInfo.rcMonitor, main: info.monitorInfo.dwFlags & 1 != 0 }
            })
        })
        .collect()
}

/// Applies dock settings on every screen; closes docks on screens where it is off.
pub fn sync(wires: &Wires) {
    let active: Vec<String> = screens().into_iter().filter(|s| !s.main && mode(&s.name, false) != Mode::Off).map(|s| s.name).collect();
    taskbar::cover_sides(&active);
    let mut hub = hub();
    hub.open = !active.is_empty();
    for s in &hub.sides {
        if !active.contains(&s.screen)
            && let Some(out) = &s.out
        {
            post(out, WM_CLOSE, window::OURS);
        }
    }
    for name in active {
        if hub.sides.iter().any(|x| x.screen == name) {
            continue;
        }
        hub.sides.push(Side { screen: name.clone(), out: None });
        let wires = wires.clone();
        std::thread::spawn(move || live(name, wires));
    }
}

/// Lifetime of a side dock: until its screen is removed or it is turned off.
fn live(screen: String, wires: Wires) {
    let wanted = || hub().open && screens().iter().any(|s| !s.main && s.name == screen) && mode(&screen, false) != Mode::Off;
    let run = || window::run(CLASS, |hwnd| Ok(Box::new(Dock::side(hwnd, screen.clone(), wires.clone()))));
    keep::open(&format!("dock of screen {screen}"), keep::PAUSE, wanted, run);
    hub().sides.retain(|s| s.screen != screen);
}

/// The side dock's window is ready: it gets news from now on.
pub fn joined(screen: &str, out: Outbox) {
    let mut hub = hub();
    if !hub.open {
        return post(&out, WM_CLOSE, window::OURS);
    }
    for n in &hub.last {
        out.send(n.clone());
    }
    if let Some(s) = hub.sides.iter_mut().find(|s| s.screen == screen) {
        s.out = Some(out);
    }
}

/// Forwards news from the main dock's services to the other docks.
pub fn share(n: &News) {
    use News::*;
    if !matches!(n, Apps(_) | Counts(_) | Net(_) | Volume { .. } | Mic(_) | Mixer(_) | Radios { .. } | Wifi(_) | Notes(_) | Desktops(_) | Update(_)) {
        return;
    }
    let mut hub = hub();
    for out in hub.sides.iter().filter_map(|s| s.out.as_ref()) {
        out.send(n.clone());
    }
    hub.last.retain(|o| std::mem::discriminant(o) != std::mem::discriminant(n));
    hub.last.push(n.clone());
}

fn post(out: &Outbox, msg: u32, wp: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(out.hwnd as _)), msg, WPARAM(wp), LPARAM(0));
    }
}

pub fn tell(msg: u32, wp: usize) {
    hub().sides.iter().filter_map(|s| s.out.as_ref()).for_each(|o| post(o, msg, wp));
}

/// Closes them all and briefly waits for them to finish.
pub fn close() {
    hub().open = false;
    tell(WM_CLOSE, window::OURS);
    let until = Instant::now() + Duration::from_secs(1);
    while !hub().sides.is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_screen_mode_falls_back_and_clamps_main_off() {
        assert_eq!(mode_from(None, true, true, false), Mode::Show);
        assert_eq!(mode_from(None, true, false, true), Mode::Tuck);
        assert_eq!(mode_from(None, false, true, false), Mode::Off);
        assert_eq!(mode_from(None, false, false, true), Mode::Tuck);
        assert_eq!(mode_from(Some(0), false, true, true), Mode::Show);
        assert_eq!(mode_from(Some(1), true, false, false), Mode::Tuck);
        assert_eq!(mode_from(Some(2), false, false, false), Mode::Off);
        assert_eq!(mode_from(Some(2), true, false, false), Mode::Show);
    }

    #[test]
    fn the_other_docks_hear_of_an_update() {
        share(&News::Update(crate::update::State::Latest));
        share(&News::Spectrum([0.0; crate::bands::BANDS]));
        let last = &hub().last;
        assert!(last.iter().any(|n| matches!(n, News::Update(_))) && !last.iter().any(|n| matches!(n, News::Spectrum(_))));
    }
}
