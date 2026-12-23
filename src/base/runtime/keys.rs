//! Pressing keyboard shortcuts on the user's behalf.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Presses the keys in order and releases them in reverse. False if Windows did not let it through (a window
/// running as administrator is in front).
pub fn chord(keys: &[VIRTUAL_KEY]) -> bool {
    let key = |k: VIRTUAL_KEY, up: bool| {
        let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        if matches!(k, VK_LEFT | VK_RIGHT | VK_LWIN) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: flags, ..Default::default() } } }
    };
    let all: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) == all.len() as u32 }
}
