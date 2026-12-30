//! Caps Lock: whether it is on, asked anew after every press.

use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VIRTUAL_KEY};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Caps Lock was pressed; wParam: is it on now?
pub const WM_CAPS: u32 = WM_APP + 14;

/// Asks a moment later, when Windows has taken the key in, and sends `WM_CAPS`.
pub fn look(hwnd: HWND) {
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        let on = locked(VK_CAPITAL);
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), WM_CAPS, WPARAM(on as usize), LPARAM(0));
        }
    });
}

/// Only for a new thread: that starts with the keys as they are, an older one knows those it was given itself and
/// misses what was pressed on the lock screen.
fn locked(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) & 1 != 0 }
}
