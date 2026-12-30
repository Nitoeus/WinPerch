//! Keyboard and mouse wheel: which keys are held, what a key types, and shortcuts pressed on the user's behalf.

use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::WPARAM;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// One notch of an ordinary mouse wheel.
const NOTCH: i32 = 120;
/// What is left of a turn counts no more after this long.
const PAUSE: Duration = Duration::from_millis(700);

pub fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// Is Ctrl held for a shortcut? AltGr, with which many keyboards type "@" or "#", reaches programs as Ctrl and Alt.
pub fn ctrl() -> bool {
    down(VK_CONTROL) && !down(VK_MENU)
}

/// What a key types on the user's keyboard, Ctrl left out: "+" and "-" lie elsewhere on each.
pub fn typed(key: VIRTUAL_KEY) -> Option<char> {
    let mut held = [0u8; 256];
    held[VK_SHIFT.0 as usize] = if down(VK_SHIFT) { 0x80 } else { 0 };
    let mut text = [0u16; 4];
    let n = unsafe {
        let layout = GetKeyboardLayout(0);
        let place = MapVirtualKeyExW(key.0 as u32, MAPVK_VK_TO_VSC, Some(layout));
        // 4: a letter waiting for its accent is left alone.
        ToUnicodeEx(key.0 as u32, place, &held, &mut text, 4, Some(layout))
    };
    (n == 1).then(|| char::from_u32(text[0] as u32)).flatten()
}

/// True for a key that enlarges, false for one that makes smaller: the one that types "+" or "-", and those of the
/// number pad.
pub fn larger(key: VIRTUAL_KEY) -> Option<bool> {
    match (key, typed(key)) {
        (VK_ADD | VK_OEM_PLUS, _) | (_, Some('+')) => Some(true),
        (VK_SUBTRACT | VK_OEM_MINUS, _) | (_, Some('-')) => Some(false),
        _ => None,
    }
}

/// Whole notches the wheel has turned, up being positive. Touchpads and fine wheels send small parts of one: they are
/// added up.
pub fn notches(wp: WPARAM) -> i32 {
    thread_local!(static REST: Cell<(i32, Option<Instant>)> = const { Cell::new((0, None)) });
    let (rest, at) = REST.get();
    let rest = if at.is_some_and(|t| t.elapsed() < PAUSE) { rest } else { 0 };
    let (n, rest) = whole(rest, (wp.0 >> 16) as i16 as i32);
    REST.set((rest, Some(Instant::now())));
    n
}

fn whole(rest: i32, turn: i32) -> (i32, i32) {
    // Turned back: what was left the other way does not hold it up.
    let all = turn + if rest.signum() == turn.signum() { rest } else { 0 };
    (all / NOTCH, all % NOTCH)
}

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

/// Holds keys for the thread of a test, and nothing else.
#[cfg(test)]
pub fn hold(keys: &[VIRTUAL_KEY]) {
    let mut state = [0u8; 256];
    keys.iter().for_each(|k| state[k.0 as usize] = 0x80);
    unsafe { SetKeyboardState(&state) }.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altgr_is_not_ctrl() {
        hold(&[VK_CONTROL]);
        assert!(ctrl());
        hold(&[VK_CONTROL, VK_MENU]);
        assert!(!ctrl() && down(VK_MENU));
        hold(&[]);
        assert!(!ctrl());
    }

    #[test]
    fn plus_is_found_where_it_lies() {
        // On this computer's own keyboard, whatever that is.
        let layout = unsafe { GetKeyboardLayout(0) };
        let key = unsafe { VkKeyScanExW('+' as u16, layout) };
        assert_ne!(key, -1);
        hold(if key >> 8 & 1 == 1 { &[VK_CONTROL, VK_SHIFT] } else { &[VK_CONTROL] });
        assert_eq!(larger(VIRTUAL_KEY(key as u16 & 0xff)), Some(true));
        hold(&[VK_CONTROL]);
        assert_eq!((larger(VK_ADD), larger(VK_SUBTRACT), larger(VK_A)), (Some(true), Some(false), None));
        hold(&[]);
    }

    #[test]
    fn small_turns_add_up_to_whole_notches() {
        let turn = |parts: &[i32]| {
            let mut rest = 0;
            parts.iter().map(|p| { let (n, r) = whole(rest, *p); rest = r; n }).collect::<Vec<_>>()
        };
        assert_eq!(turn(&[120, -120, 240]), [1, -1, 2]);
        assert_eq!(turn(&[10; 24]).iter().sum::<i32>(), 2);
        assert_eq!(turn(&[-30, -30, -30, -30]), [0, 0, 0, -1]);
        // Turned back halfway: a full notch is needed the other way.
        assert_eq!(turn(&[100, -100, -20]), [0, 0, -1]);
        let send = |by: i16| notches(WPARAM((by as u16 as usize) << 16));
        assert_eq!((send(60), send(60), send(-120)), (0, 1, -1));
    }
}