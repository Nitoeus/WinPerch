//! Hides the Windows taskbar and always brings it back. Before hiding, the old setting is written to a file:
//! even if the process dies, `restore` knows it.

use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

fn note() -> PathBuf {
    crate::log::dir().join("taskbar.txt")
}

/// Is the taskbar hidden because of us?
pub fn hidden() -> bool {
    note().exists()
}

/// Windows' own taskbar. Our window that takes tray icons has the same class, and so do those of other docks
/// (AeroDock); only Explorer's one counts.
pub fn window() -> Option<HWND> {
    unsafe {
        let mut last = None;
        // Must not loop if the order changes.
        for _ in 0..100 {
            let h = FindWindowExW(None, last, w!("Shell_TrayWnd"), None).ok()?;
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if crate::held::path_of(pid).is_some_and(|p| is_explorer(&p)) {
                return Some(h);
            }
            last = Some(h);
        }
        None
    }
}

fn is_explorer(path: &str) -> bool {
    path.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"))
}

/// Our dock is on other screens too: the taskbars there are hidden as well.
static COVERED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn monitor_name(hwnd: HWND) -> Option<String> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO) }.as_bool().then(|| {
        let n = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
        String::from_utf16_lossy(&info.szDevice[..n])
    })
}

fn covered(bar: HWND) -> bool {
    let Some(name) = monitor_name(bar) else { return false };
    COVERED.lock().unwrap_or_else(|e| e.into_inner()).contains(&name)
}

/// Windows taskbars on other screens.
fn sides() -> Vec<HWND> {
    let mut all = Vec::new();
    while let Ok(h) = unsafe { FindWindowExW(None, all.last().copied(), w!("Shell_SecondaryTrayWnd"), None) } {
        // Must not loop if the order changes.
        if all.contains(&h) {
            break;
        }
        all.push(h);
    }
    all
}

fn show(bar: HWND, on: bool) {
    unsafe {
        if IsWindowVisible(bar).as_bool() != on {
            let _ = ShowWindow(bar, if on { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

pub fn cover_sides(screens: &[String]) {
    *COVERED.lock().unwrap_or_else(|e| e.into_inner()) = screens.to_vec();
    if hidden() {
        sides().into_iter().for_each(|b| show(b, !covered(b)));
    }
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
}

/// Hides the taskbar on the main screen, and those on other screens if they have a dock too.
pub fn hide() {
    let Some(bar) = window() else { return };
    unsafe {
        let mut d = data(bar);
        if !note().exists() {
            let state = SHAppBarMessage(ABM_GETSTATE, &mut d);
            // If the old setting could not be saved, do not touch the taskbar.
            if !crate::disk::write(&note(), &state.to_string()) {
                return;
            }
        }
        d.lParam = LPARAM(ABS_AUTOHIDE as isize);
        SHAppBarMessage(ABM_SETSTATE, &mut d);
        let _ = ShowWindow(bar, SW_HIDE);
    }
    for b in sides() {
        if covered(b) {
            show(b, false);
        }
    }
}

/// If Explorer showed the taskbar on its own, hides it again. Does not interfere once restoring has started.
pub fn hide_again() {
    if !note().exists() {
        return;
    }
    if let Some(bar) = window() {
        show(bar, false);
    }
    for b in sides() {
        if covered(b) {
            show(b, false);
        }
    }
}

/// Brings the taskbar back with its old setting. Does nothing if it was not hidden.
pub fn restore() {
    if !note().exists() {
        return;
    }
    let Some(bar) = window() else { return };
    // Better a taskbar with the usual setting than none.
    let text = crate::disk::read(&note()).unwrap_or_default();
    unsafe {
        let _ = ShowWindow(bar, SW_SHOWNA);
        let mut d = data(bar);
        d.lParam = LPARAM(text.trim().parse().unwrap_or(0));
        SHAppBarMessage(ABM_SETSTATE, &mut d);
    }
    let _ = std::fs::remove_file(note());
    // A hide coming in between must not remain before the note is deleted.
    show(bar, true);
    sides().into_iter().for_each(|b| show(b, true));
}

/// Reserves room at the bottom edge so maximised windows do not go under the dock.
pub fn reserve(hwnd: HWND, strip: RECT) {
    unsafe {
        let mut d = data(hwnd);
        d.uCallbackMessage = crate::window::WM_APPBAR;
        SHAppBarMessage(ABM_NEW, &mut d);
        let height = strip.bottom - strip.top;
        d.uEdge = ABE_BOTTOM;
        d.rc = strip;
        SHAppBarMessage(ABM_QUERYPOS, &mut d);
        d.rc.top = d.rc.bottom - height;
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
}

/// Top-left corners of screens whose area was narrowed by hand.
static NARROWED: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

/// Gives the reserved room back to windows on screen `screen`.
pub fn release(hwnd: HWND, screen: RECT) {
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
    let mut all = NARROWED.lock().unwrap_or_else(|e| e.into_inner());
    let was_narrowed = if let Some(i) = all.iter().position(|p| *p == (screen.left, screen.top)) {
        all.remove(i);
        true
    } else {
        false
    };
    if was_narrowed || (hidden() && room(screen).is_some_and(|r| r.bottom < screen.bottom)) {
        set_room(screen, screen.bottom, true);
    }
}

fn room(strip: RECT) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let middle = POINT { x: (strip.left + strip.right) / 2, y: strip.top };
    unsafe { GetMonitorInfoW(MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool().then_some(info.rcWork)
}

/// Where the area for windows ends on the screen of this strip.
pub fn area_end(strip: RECT) -> Option<i32> {
    room(strip).map(|r| r.bottom)
}

/// Do maximised windows stay out of this strip?
pub fn is_free(strip: RECT) -> bool {
    room(strip).is_none_or(|r| r.bottom <= strip.top)
}

/// `tell`: announced to other programs too.
fn set_room(at: RECT, bottom: i32, tell: bool) {
    if let Some(mut r) = room(at) {
        r.bottom = bottom;
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut _ as _), if tell { SPIF_SENDCHANGE } else { Default::default() });
        }
    }
}

/// If Explorer did not reserve room, or kept more than the strip, ends the area at the strip without it. Not a permanent setting. Not announced:
/// when Explorer heard it, it reopened the area at once and windows went up and down.
pub fn narrow(strip: RECT) {
    let Some(screen) = crate::sides::screens().into_iter().map(|s| s.rect).find(|r| r.left == strip.left && r.bottom == strip.bottom) else { return };
    let mut all = NARROWED.lock().unwrap_or_else(|e| e.into_inner());
    if !all.contains(&(screen.left, screen.top)) {
        all.push((screen.left, screen.top));
    }
    set_room(strip, strip.top, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explorer_owns_the_real_taskbar() {
        assert!(is_explorer("C:\\Windows\\explorer.exe") && is_explorer("C:\\WINDOWS\\Explorer.EXE"));
        assert!(!is_explorer("C:\\Apps\\AeroDock\\aerodock.exe") && !is_explorer("C:\\explorer.exe\\other.exe"));
    }
}
