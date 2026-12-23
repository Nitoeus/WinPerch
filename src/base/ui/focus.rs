//! Brings a window to the front and checks that it really came. Windows silently refuses a foreground request
//! if another process got the last input (games listen to the mouse all the time); an always-on-top
//! full-screen game can also cover the window brought forward.

use crate::{log, window};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Sequence of the latest request: when a new one comes the old one is dropped.
static TURN: AtomicU32 = AtomicU32::new(0);
static WANTED: AtomicIsize = AtomicIsize::new(0);

pub fn bring(h: HWND) {
    unsafe {
        let turn = TURN.fetch_add(1, Relaxed) + 1;
        WANTED.store(h.0 as isize, Relaxed);
        let before = GetForegroundWindow().0 as isize;
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        ask(h);
        let h = h.0 as isize;
        // A stuck app must not stall the UI.
        std::thread::spawn(move || follow(HWND(h as _), HWND(before as _), turn));
    }
}

/// Drops this window's pending request; does not touch it if another was requested meanwhile.
pub fn cancel(h: HWND) {
    if WANTED.load(Relaxed) == h.0 as isize {
        TURN.fetch_add(1, Relaxed);
    }
}

/// The right to take the foreground belongs to the process that sent the last input: an empty mouse input
/// grants it.
fn ask(h: HWND) {
    unsafe {
        if !SetForegroundWindow(h).as_bool() || GetForegroundWindow() != h {
            SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(h);
        }
    }
}

fn follow(h: HWND, before: HWND, turn: u32) {
    for (n, wait) in [40, 80, 150, 250, 400].into_iter().enumerate() {
        std::thread::sleep(Duration::from_millis(wait));
        unsafe {
            if TURN.load(Relaxed) != turn || !IsWindow(Some(h)).as_bool() {
                return;
            }
            let now = GetForegroundWindow();
            if arrived(now, h, before) {
                if !uncover(h, n >= 3) && n > 0 {
                    return;
                }
            } else if now.is_invalid() || now == before || process(now) == GetCurrentProcessId() {
                if n == 0 { ask(h) } else { force(h, now) }
            } else {
                // The user switched to another window meanwhile.
                return;
            }
        }
    }
    if !arrived(unsafe { GetForegroundWindow() }, h, before) {
        log::line("could not bring the window to the front");
    }
}

fn process(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// Is the window itself or a dialog it opened in front?
fn arrived(now: HWND, h: HWND, before: HWND) -> bool {
    now == h || (!now.is_invalid() && now != before && process(now) == process(h))
}

/// Attaches to the input queue of the foreground app and gets permission on its behalf.
fn force(h: HWND, now: HWND) {
    unsafe {
        // To attach, this thread needs a queue too.
        let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(now, None));
        let joined = other != 0 && other != me && !IsHungAppWindow(now).as_bool() && AttachThreadInput(me, other, true).as_bool();
        let _ = BringWindowToTop(h);
        let _ = SetForegroundWindow(h);
        if joined {
            let _ = AttachThreadInput(me, other, false);
        }
        if GetForegroundWindow() != h {
            SwitchToThisWindow(h, true);
        }
    }
}

/// Sends screen-covering "always on top" windows above this one to the back; `hard`: minimises them. True if
/// such a window exists.
fn uncover(h: HWND, hard: bool) -> bool {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if topmost(h) || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return false;
        }
        let over: Vec<HWND> = window::stack().take_while(|w| *w != h).filter(|w| topmost(*w) && covers(*w, info.rcMonitor)).collect();
        for w in &over {
            let _ = if hard { ShowWindowAsync(*w, SW_MINIMIZE).ok() } else { SetWindowPos(*w, Some(h), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
        }
        !over.is_empty()
    }
}

fn topmost(h: HWND) -> bool {
    WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32).contains(WS_EX_TOPMOST)
}

/// Windows that cover the whole screen but are not apps, such as graphics card and chat overlays.
pub fn is_overlay(h: HWND) -> bool {
    let style = WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32);
    !style.contains(WS_EX_APPWINDOW) && (style.contains(WS_EX_TOOLWINDOW) || style.contains(WS_EX_TRANSPARENT) || style.contains(WS_EX_NOACTIVATE))
}

fn covers(w: HWND, screen: RECT) -> bool {
    unsafe {
        let (mut r, mut cloaked) = (RECT::default(), 0u32);
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        IsWindowVisible(w).as_bool()
            && !IsIconic(w).as_bool()
            && cloaked == 0
            && !is_overlay(w)
            && GetWindowRect(w, &mut r).is_ok()
            && r.left <= screen.left
            && r.top <= screen.top
            && r.right >= screen.right
            && r.bottom >= screen.bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::core::w;

    /// Runs on its own hidden desktop; does not touch the user's windows.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_topmost_game_goes_behind_the_chosen_window() {
        let run = || unsafe {
            const ALL: u32 = 0x1000_0000;
            let desk = CreateDesktopW(w!("WinPerchFocusTest"), None, None, DESKTOP_CONTROL_FLAGS(0), ALL, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            // On an empty desktop, the first window to take focus loads the Windows text input service into this process;
            // that can hang too.
            let make = |ex, x, y, w, h| {
                let h = CreateWindowExW(ex, w!("STATIC"), w!("test"), WS_POPUP, x, y, w, h, None, None, None, None).unwrap();
                let _ = ShowWindow(h, SW_SHOWNA);
                h
            };
            let chosen = make(WINDOW_EX_STYLE(0), 100, 100, 400, 300);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            assert!(GetMonitorInfoW(MonitorFromWindow(chosen, MONITOR_DEFAULTTONEAREST), &mut info).as_bool());
            let s = info.rcMonitor;
            let game = make(WS_EX_TOPMOST, s.left, s.top, s.right - s.left, s.bottom - s.top);
            let small = make(WS_EX_TOPMOST, 0, 0, 200, 200);
            assert!(uncover(chosen, false));
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            assert!(!topmost(game) && topmost(small) && IsWindowVisible(game).as_bool());
            assert!(!uncover(chosen, false));
            let order: Vec<HWND> = window::stack().collect();
            let at = |h| order.iter().position(|x| *x == h).unwrap();
            assert!(at(small) < at(chosen) && at(chosen) < at(game));
        };
        std::thread::spawn(run).join().unwrap();
    }
}
