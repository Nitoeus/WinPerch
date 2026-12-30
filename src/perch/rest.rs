//! Resting: the perch's slim, resting or hidden state based on the foreground window.

use super::*;

/// Resting perch according to the options. `big`: line, perch or nothing over a maximised window.
pub(super) fn rest_as(real: View, off: bool, big: u32) -> View {
    match (real, big) {
        _ if off => View::Hidden,
        (View::Slim, 1) => View::Rest,
        (View::Slim, 2) => View::Hidden,
        _ => real,
    }
}

/// What should show on that screen given the foreground window?
pub fn rest_for(front: HWND, monitor: HMONITOR) -> View {
    unsafe {
        let here = !front.is_invalid() && MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) == monitor;
        // Start or a flyout on another screen says nothing about this one: a film goes on here.
        if here && is_shell_ui(front) {
            return View::Rest;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return View::Rest;
        }
        // When focus is on another screen or on the desktop, the window under the perch is checked; if a
        // normal window on the same screen was switched to (e.g. Alt+Tab from full screen), it comes forward.
        let spot = POINT { x: (info.rcMonitor.left + info.rcMonitor.right) / 2, y: info.rcMonitor.top + 10 };
        let mut r = RECT::default();
        let front = if here && !is_overlay(front) && !is_desktop(front) { front } else { window_under(spot) };
        if front.is_invalid() || is_desktop(front) || GetWindowRect(front, &mut r).is_err() {
            return View::Rest;
        }
        let captioned = WINDOW_STYLE(GetWindowLongW(front, GWL_STYLE) as u32).contains(WS_CAPTION);
        rest_shape(r, info.rcMonitor, IsZoomed(front).as_bool(), captioned)
    }
}

fn is_shell_ui(h: HWND) -> bool {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    matches!(
        String::from_utf16_lossy(&name[..n]).as_str(),
        "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "TaskSwitcherWnd" | "Windows.UI.Core.CoreWindow" | "WinPerch.Dock" | "WinPerch.SideDock" | "WinPerch.Perch" | "WinPerch.SidePerch"
    )
}

fn is_desktop(h: HWND) -> bool {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Topmost real window at the point. Layered, tool and cloaked windows are skipped.
fn window_under(spot: POINT) -> HWND {
    unsafe {
        for h in window::stack() {
            let mut r = RECT::default();
            if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !is_overlay(h) && GetWindowRect(h, &mut r).is_ok() && PtInRect(&r, spot).as_bool() {
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
                if cloaked == 0 {
                    return h;
                }
            }
        }
        HWND::default()
    }
}

pub fn rest_shape(r: RECT, screen: RECT, zoomed: bool, captioned: bool) -> View {
    let covers = r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom;
    // With the taskbar hidden a maximised window also covers the screen; one with a title bar is not a
    // game/video.
    if covers && !(zoomed && captioned) {
        View::Hidden
    } else if zoomed {
        View::Slim
    } else {
        View::Rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_choose_the_resting_perch_but_never_over_a_game() {
        assert_eq!([0, 1, 2].map(|b| rest_as(View::Slim, false, b)), [View::Slim, View::Rest, View::Hidden]);
        assert_eq!([0, 1, 2].map(|b| rest_as(View::Hidden, false, b)), [View::Hidden; 3]);
        assert_eq!([0, 1, 2].map(|b| rest_as(View::Rest, false, b)), [View::Rest; 3]);
        assert_eq!(rest_as(View::Rest, true, 1), View::Hidden);
    }

    #[test]
    fn hides_for_games_but_only_slims_for_maximised_windows() {
        let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let over = RECT { left: -8, top: -8, right: 1928, bottom: 1088 };
        let above_taskbar = RECT { left: -8, top: -8, right: 1928, bottom: 1040 };
        let small = RECT { left: 100, top: 100, right: 900, bottom: 700 };
        assert_eq!(rest_shape(screen, screen, false, false), View::Hidden);
        assert_eq!(rest_shape(screen, screen, true, false), View::Hidden);
        assert_eq!(rest_shape(over, screen, true, true), View::Slim);
        assert_eq!(rest_shape(above_taskbar, screen, true, true), View::Slim);
        assert_eq!(rest_shape(small, screen, false, true), View::Rest);
    }
}
