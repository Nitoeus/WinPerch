//! Sizes maximised and half-screen snapped windows to fit the dock.
//!
//! Windows can take back the room reserved on a side screen. Requesting the area again and again makes
//! windows jitter; instead, only a window that overflows under the dock is shortened.

use crate::focus::is_overlay;
use crate::perch::{rest_shape, view::View};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

windows::core::link!("user32.dll" "system" fn IsWindowArranged(hwnd: HWND) -> BOOL);

/// When the same window is checked again in a row, it waits this long: the previous request has not landed
/// yet.
const PAUSE: Duration = Duration::from_millis(250);
/// An app that keeps taking its height back is left alone from then on.
const TRIES: u32 = 5;
const FORGET: Duration = Duration::from_secs(60);

/// Can a window be touched?
#[derive(PartialEq)]
enum May {
    Now,
    /// The previous request has not landed yet.
    Later,
    /// It keeps taking its height back.
    Not,
}

#[derive(Default)]
pub struct Fit {
    asked: HashMap<isize, (Instant, u32)>,
}

/// New bottom edge of the window; None if it should not be touched. A maximised window's invisible border
/// overflows the screen by a few pixels; that margin is kept.
fn new_bottom(r: RECT, screen: RECT, limit: i32, zoomed: bool) -> Option<i32> {
    if limit < screen.bottom {
        (r.bottom >= screen.bottom && r.top < limit).then(|| limit + (r.bottom - screen.bottom).min(24))
    } else {
        // The dock no longer reserves room: a shortened window grows back.
        (zoomed && r.bottom < screen.bottom).then(|| screen.bottom + (screen.left - r.left).clamp(0, 24))
    }
}

/// New bottom edge of a maximised window left at one of the `old` lines after the dock became lower.
fn grown(r: RECT, screen: RECT, old: &[i32], limit: i32) -> Option<i32> {
    let edge = (screen.left - r.left).clamp(0, 24);
    old.contains(&(r.bottom - edge)).then_some(limit + edge)
}

impl Fit {
    fn may(&mut self, h: isize, now: Instant) -> May {
        let (last, n) = self.asked.get(&h).copied().unwrap_or((now, 0));
        let since = now.duration_since(last);
        let n = if since > FORGET || (n < TRIES && since > 20 * PAUSE) { 0 } else { n };
        if n >= TRIES {
            return May::Not;
        }
        if n > 0 && since < PAUSE {
            return May::Later;
        }
        self.asked.insert(h, (now, n + 1));
        May::Now
    }

    /// `limit`: lowest line windows may reach. True if the window overflows: check again shortly.
    pub fn one(&mut self, h: HWND, monitor: HMONITOR, screen: RECT, limit: i32) -> bool {
        self.size(h, monitor, screen, |r, zoomed| new_bottom(r, screen, limit, zoomed))
    }

    /// Stretches maximised windows that stayed at one of the `old` lines down to `limit`.
    pub fn grow(&mut self, monitor: HMONITOR, screen: RECT, old: &[i32], limit: i32) {
        for h in windows() {
            self.size(h, monitor, screen, |r, zoomed| if zoomed { grown(r, screen, old, limit) } else { None });
        }
    }

    /// `bottom`: new bottom edge of a maximised or snapped window, None to leave it. True if it has to change and may.
    fn size(&mut self, h: HWND, monitor: HMONITOR, screen: RECT, bottom: impl Fn(RECT, bool) -> Option<i32>) -> bool {
        unsafe {
            let zoomed = IsZoomed(h).as_bool();
            if !(zoomed || IsWindowArranged(h).as_bool()) || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || is_overlay(h) || MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != monitor {
                return false;
            }
            let (mut r, mut cloaked) = (RECT::default(), 0u32);
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            if cloaked != 0 || GetWindowRect(h, &mut r).is_err() {
                return false;
            }
            let captioned = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32).contains(WS_CAPTION);
            // Full-screen games and videos are not touched.
            if rest_shape(r, screen, zoomed, captioned) == View::Hidden {
                return false;
            }
            let Some(bottom) = bottom(r, zoomed) else { return false };
            let may = self.may(h.0 as isize, Instant::now());
            if may == May::Now {
                let _ = SetWindowPos(h, None, 0, 0, r.right - r.left, bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS);
            }
            may != May::Not
        }
    }

    /// All windows on the screen. True if one overflowed: check again shortly.
    pub fn all(&mut self, monitor: HMONITOR, screen: RECT, limit: i32) -> bool {
        let all = windows();
        self.asked.retain(|h, _| all.iter().any(|x| x.0 as isize == *h));
        all.into_iter().filter(|h| self.one(*h, monitor, screen, limit)).count() > 0
    }
}

fn windows() -> Vec<HWND> {
    extern "system" fn add(h: HWND, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: RECT = RECT { left: 2560, top: -271, right: 6400, bottom: 1889 };

    #[test]
    fn only_windows_under_the_dock_are_cut() {
        let at = |l, t, r, b| RECT { left: l, top: t, right: r, bottom: b };
        // Maximised Discord, with its invisible border.
        assert_eq!(new_bottom(at(2552, -279, 6408, 1897), SIDE, 1772, true), Some(1780));
        assert_eq!(new_bottom(at(2552, -279, 6408, 1780), SIDE, 1772, true), None);
        // Borderless maximised and half screen.
        assert_eq!(new_bottom(SIDE, SIDE, 1772, true), Some(1772));
        assert_eq!(new_bottom(at(2550, -271, 4490, 1899), SIDE, 1772, false), Some(1782));
        // When the dock hides, shortened windows grow back; half-screen ones stay as they are.
        assert_eq!(new_bottom(at(2552, -279, 6408, 1780), SIDE, SIDE.bottom, true), Some(1897));
        assert_eq!(new_bottom(at(2552, -279, 6408, 1897), SIDE, SIDE.bottom, true), None);
        assert_eq!(new_bottom(at(2550, -271, 4490, 900), SIDE, SIDE.bottom, false), None);
    }

    #[test]
    fn windows_left_at_the_old_line_follow_a_lower_dock() {
        let at = |l, b| RECT { left: l, top: -268, right: 6408, bottom: b };
        // With its invisible border, and borderless.
        assert_eq!(grown(at(2552, 1789), SIDE, &[1781], 1803), Some(1811));
        assert_eq!(grown(at(2560, 1781), SIDE, &[1781], 1803), Some(1803));
        // Already in place, or ending somewhere of its own choice.
        assert_eq!(grown(at(2552, 1811), SIDE, &[1781], 1803), None);
        assert_eq!(grown(at(2552, 1500), SIDE, &[1781], 1803), None);
    }

    #[test]
    fn a_stubborn_window_is_left_alone() {
        let (mut f, t) = (Fit::default(), Instant::now());
        let all: Vec<May> = (0..300).map(|i| f.may(1, t + Duration::from_millis(100 * i))).collect();
        assert_eq!(all.iter().filter(|m| **m == May::Now).count(), TRIES as usize);
        // Then nobody has to look again.
        let end = all.iter().position(|m| *m == May::Not).unwrap();
        assert!(end < 20 && all[end..].iter().all(|m| *m == May::Not));
        assert!(f.may(1, t + Duration::from_secs(120)) == May::Now);
        assert!(f.may(2, t) == May::Now);
    }

    /// A real maximised window shrinks, then grows back. Runs on its own hidden desktop.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_maximised_window_is_cut_and_grows_back() {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        use windows::core::w;
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchFitTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            for screen in crate::sides::screens() {
                // Windows does not stretch a maximised window beyond the work area: it is tried wherever it
                // is at the moment.
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                assert!(GetMonitorInfoW(screen.handle, &mut info).as_bool());
                let s = info.rcWork;
                // On an empty desktop, the first window to take focus loads the Windows text input service into this process;
                // that can hang too.
                let make = |style| {
                    let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("test"), style, s.left + 100, s.top + 100, 400, 300, None, None, None, None).unwrap();
                    let _ = ShowWindow(h, SW_SHOWNA);
                    h
                };
                let (big, free, game) = (make(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE), make(WS_OVERLAPPEDWINDOW), make(WS_POPUP));
                let turn = || {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                };
                let rect = |h| {
                    let mut r = RECT::default();
                    GetWindowRect(h, &mut r).unwrap();
                    r
                };
                SetWindowPos(game, None, s.left, s.top, s.right - s.left, s.bottom - s.top, SWP_NOZORDER).unwrap();
                let edge = s.left - rect(big).left;
                turn();
                let (was, loose) = (rect(big), rect(free));
                assert!(was.bottom >= s.bottom, "{was:?}");
                let limit = s.bottom - 117;
                let mut f = Fit::default();
                assert!(f.all(screen.handle, s, limit));
                turn();
                assert_eq!(rect(big).bottom, limit + edge);
                assert!(IsZoomed(big).as_bool() && !f.all(screen.handle, s, limit));
                assert!((rect(free), rect(game)) == (loose, s));
                // The dock became lower.
                Fit::default().grow(screen.handle, s, &[limit], limit + 30);
                turn();
                assert_eq!(rect(big).bottom, limit + 30 + edge);
                assert!((rect(free), rect(game)) == (loose, s));
                assert!(Fit::default().all(screen.handle, s, s.bottom));
                turn();
                assert_eq!(rect(big), was);
                for h in [big, free, game] {
                    DestroyWindow(h).unwrap();
                }
            }
        };
        std::thread::spawn(run).join().unwrap();
    }
}
