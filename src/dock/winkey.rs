//! When the Win key is pressed on its own, the dock's menu opens instead of Windows' Start; Print Screen,
//! Win+Print Screen and Win+Shift+S take our screenshot instead of Windows'.
//!
//! Windows opens its own menu when Win is released with no other key in between. So the release is held back
//! and "dummy key, Win released" is sent instead. The dummy key is still down while Win is released: even if
//! a new Win press comes in between during rapid presses, the release does not count as alone. Shortcuts like
//! Win+E and other keys are not touched.
//!
//! The hook is in the supervisor process: Windows does not call a process's keyboard hook while its own window
//! is in front if it also takes raw keyboard input, and the perch does (Caps Lock). In the same process, the
//! second Win press opened Windows' menu over ours. It is not installed at all while nothing here is wanted.

use super::{CLASS, SETTING, find};
use crate::options::{self, Opt};
use crate::window::{self, WM_SHOOT, WM_START};
use crate::{log, perch, sys};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// Window of the listener; the UI process talks to it.
const EAR: PCWSTR = w!("WinPerch.WinKey");
/// A key that is on no keyboard.
const MASK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Mark of keys we sent.
const OURS: usize = 0xAD0C;
/// Windows may silently remove a slow hook; it is reinstalled at this interval.
const RENEW_MS: u32 = 5 * 60 * 1000;
const WM_RENEW: u32 = WM_APP + 1;
const WM_SYNC: u32 = WM_APP + 2;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Pass,
    /// Hold the key, send the dummy key and Win's release instead, open the menu.
    Open,
    /// A Win whose press was not seen was released: open neither Windows' menu nor ours.
    Hush,
    /// Ctrl+Esc: hold the key, open the menu.
    OpenNow,
    /// Hold the key, take a screenshot.
    Shoot(Want),
    /// Hold the key.
    Eat,
}

/// What a screenshot key asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Want {
    Area,
    Screen,
}

#[derive(Default)]
struct Keys {
    /// The Win key that is down.
    win: Option<VIRTUAL_KEY>,
    /// No other key was pressed since Win went down.
    alone: bool,
    /// The Esc of Ctrl+Esc was held back; its release will be held too.
    esc: bool,
    /// The key that took a screenshot was held back; so are its repeats and its release.
    shot: Option<VIRTUAL_KEY>,
}

impl Keys {
    /// `was_down`: the key was already down before this event. `plain_ctrl`: only Ctrl is down. `ready`: the dock is on screen,
    /// the menu can open. `shoots`: what screenshot the key asks for, together with what is down.
    fn press(&mut self, key: VIRTUAL_KEY, down: bool, was_down: bool, plain_ctrl: impl Fn() -> bool, ready: impl Fn() -> bool, shoots: impl Fn() -> Option<Want>) -> Do {
        match (key, down) {
            (k, true) if self.shot == Some(k) => Do::Eat,
            (k, false) if self.shot.take_if(|s| *s == k).is_some() => Do::Eat,
            (_, true) if let Some(want) = shoots() => {
                (self.shot, self.alone) = (Some(key), false);
                Do::Shoot(want)
            }
            (VK_LWIN | VK_RWIN, true) => {
                match self.win {
                    // If its last release was not heard (Win+L, administrator window) this is a new press.
                    Some(held) if held == key && !was_down => self.alone = true,
                    None => (self.win, self.alone) = (Some(key), true),
                    // The other Win key: no longer alone. The same one held down is a repeat.
                    Some(held) if held != key => self.alone = false,
                    _ => {}
                }
                Do::Pass
            }
            (VK_LWIN | VK_RWIN, false) => {
                let alone = std::mem::take(&mut self.alone);
                match self.win.take() {
                    Some(held) if held == key && alone && ready() => Do::Open,
                    None if was_down && ready() => Do::Hush,
                    _ => Do::Pass,
                }
            }
            (VK_ESCAPE, true) if self.esc => Do::Eat,
            (VK_ESCAPE, true) if plain_ctrl() && ready() => {
                (self.esc, self.alone) = (true, false);
                Do::OpenNow
            }
            (VK_ESCAPE, false) if std::mem::take(&mut self.esc) => Do::Eat,
            (_, true) => {
                self.alone = false;
                Do::Pass
            }
            // Releasing another key while Win is down (W, Shift in a game) is not a shortcut.
            _ => Do::Pass,
        }
    }
}

/// Print Screen on its own or with Win, or Win+Shift+S. With other keys Windows does something else, which is left alone.
fn asks_for_shot(key: VIRTUAL_KEY, held: impl Fn(VIRTUAL_KEY) -> bool) -> Option<Want> {
    if !matches!(key, VK_SNAPSHOT | VK_S) {
        return None;
    }
    let down = [held(VK_LWIN) || held(VK_RWIN), held(VK_SHIFT), held(VK_CONTROL), held(VK_MENU)];
    match (key, down) {
        (VK_SNAPSHOT, [false, false, false, false]) | (VK_S, [true, true, false, false]) => Some(Want::Area),
        (VK_SNAPSHOT, [true, false, false, false]) => Some(Want::Screen),
        _ => None,
    }
}

thread_local! {
    /// What is listened for: the lone Win key, the screenshot keys.
    static WANTED: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    static KEYS: RefCell<Keys> = RefCell::default();
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
}

extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let next = || CallNextHookEx(None, code, wp, lp);
        if code != HC_ACTION as i32 {
            return next();
        }
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo == OURS {
            return next();
        }
        let key = VIRTUAL_KEY(k.vkCode as u16);
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
        let plain_ctrl = || held(VK_CONTROL) && ![VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held);
        let what = KEYS.with_borrow_mut(|s| {
            let (menu, shots) = WANTED.get();
            s.press(key, down, held(key), plain_ctrl, || menu && find().is_some(), || if shots { asks_for_shot(key, held).filter(|_| FindWindowW(perch::CLASS, None).is_ok()) } else { None })
        });
        match what {
            Do::Pass => return next(),
            Do::Eat => {}
            Do::Shoot(want) => {
                // Windows did not hear the key: without another key in between Win would open its menu.
                if held(VK_LWIN) || held(VK_RWIN) {
                    send(&[input(MASK, 0, KEYBD_EVENT_FLAGS(0)), input(MASK, 0, KEYEVENTF_KEYUP)]);
                }
                window::tell(perch::CLASS, WM_SHOOT, (want == Want::Screen) as usize);
            }
            // If it could not be sent the key does not count as released; then let it go its own way.
            Do::Open | Do::Hush if !release(key, k.scanCode) => return next(),
            Do::Hush => {}
            Do::Open | Do::OpenNow => window::tell(CLASS, WM_START, 0),
        }
        LRESULT(1)
    }
}

fn input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}

fn send(all: &[INPUT]) -> bool {
    unsafe { SendInput(all, size_of::<INPUT>() as i32) == all.len() as u32 }
}

/// Presses the dummy key, releases Win while it is down, then releases the dummy key.
fn release(win: VIRTUAL_KEY, scan: u32) -> bool {
    send(&[input(MASK, 0, KEYBD_EVENT_FLAGS(0)), input(win, scan as u16, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY), input(MASK, 0, KEYEVENTF_KEYUP)])
}

/// Hook of the listening thread; None while it is off.
fn put() {
    HOOK.set(unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) }.map_err(|e| log::line(&format!("cannot listen to the keys: {e}"))).ok());
}

fn take_off() {
    if let Some(h) = HOOK.take() {
        let _ = unsafe { UnhookWindowsHookEx(h) };
    }
}

/// An option or the dock changed: the listener looks at the settings again.
pub fn sync() {
    window::tell(EAR, WM_SYNC, 0);
}

/// Windows' menu opened anyway: the hook may have been removed, it is reinstalled at once.
pub fn renew() {
    window::tell(EAR, WM_RENEW, 0);
}

/// Starts the listener; called by the supervisor.
pub fn start() {
    std::thread::spawn(|| {
        if let Err(e) = listen() {
            log::line(&format!("cannot listen to the keys: {e}"));
        }
    });
}

fn listen() -> windows::core::Result<()> {
    unsafe {
        // Other programs being busy must not delay the keys.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: EAR, ..Default::default() });
        // Never shown; it only takes the messages.
        let ear = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, EAR, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
        SetTimer(Some(ear), 1, RENEW_MS, None);
        SendMessageW(ear, WM_SYNC, None, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SYNC => {
            WANTED.set((options::reread(Opt::WinKey) != 0 && sys::setting(SETTING), options::reread(Opt::ShotKeys) != 0));
            let wanted = WANTED.get().0 || WANTED.get().1;
            if wanted != HOOK.get().is_some() {
                if wanted { put() } else { take_off() }
            }
        }
        WM_TIMER | WM_RENEW if HOOK.get().is_some() => {
            take_off();
            put();
        }
        // Lives as long as the supervisor.
        WM_CLOSE => {}
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: VIRTUAL_KEY = VIRTUAL_KEY(0x45);

    fn play(keys: &[(VIRTUAL_KEY, bool)], ctrl: bool, ready: bool) -> Vec<Do> {
        let mut s = Keys::default();
        let mut held = Vec::new();
        let mut one = |k: VIRTUAL_KEY, down: bool| {
            let was = held.contains(&k);
            held.retain(|h| *h != k);
            held.extend(down.then_some(k));
            s.press(k, down, was, || ctrl, || ready, || asks_for_shot(k, |k| held.contains(&k)))
        };
        keys.iter().map(|(k, d)| one(*k, *d)).collect()
    }

    #[test]
    fn only_a_lone_win_key_opens_the_menu() {
        use Do::*;
        assert_eq!(play(&[(VK_LWIN, true), (VK_LWIN, false)], false, true), [Pass, Open]);
        // Repeats that come while held down.
        assert_eq!(play(&[(VK_RWIN, true), (VK_RWIN, true), (VK_RWIN, false)], false, true), [Pass, Pass, Open]);
        assert_eq!(play(&[(VK_LWIN, true), (E, true), (E, false), (VK_LWIN, false)], false, true), [Pass; 4]);
        // Release of a key that was already down does not count.
        assert_eq!(play(&[(VK_LWIN, true), (E, false), (VK_LWIN, false)], false, true), [Pass, Pass, Open]);
        // Two Wins together: no menu opens.
        assert_eq!(play(&[(VK_LWIN, true), (VK_RWIN, true), (VK_RWIN, false), (VK_LWIN, false)], false, true), [Pass, Pass, Pass, Hush]);
        // Without the dock Windows opens its own menu.
        assert_eq!(play(&[(VK_LWIN, true), (VK_LWIN, false)], false, false), [Pass; 2]);
        // A single press after a shortcut opens it again.
        assert_eq!(play(&[(VK_LWIN, true), (E, true), (VK_LWIN, false), (VK_LWIN, true), (VK_LWIN, false)], false, true), [Pass, Pass, Pass, Pass, Open]);
    }

    #[test]
    fn a_missed_event_does_not_bring_the_old_menu() {
        use Do::*;
        let mut s = Keys::default();
        let mut press = |down, was| s.press(VK_LWIN, down, was, || false, || true, || None);
        // The press was not heard.
        assert_eq!(press(false, true), Hush);
        assert_eq!((press(true, false), press(false, true)), (Pass, Open));
        // Win+L: the releases stayed on the lock screen; the next single press opens it again.
        assert_eq!(press(true, false), Pass);
        assert_eq!(s.press(VIRTUAL_KEY(0x4C), true, false, || false, || true, || None), Pass);
        let mut press = |down, was| s.press(VK_LWIN, down, was, || false, || true, || None);
        assert_eq!((press(true, false), press(false, true)), (Pass, Open));
        // Rapid presses.
        for _ in 0..50 {
            assert_eq!((press(true, false), press(false, true)), (Pass, Open));
        }
    }

    #[test]
    fn screenshot_keys_are_taken_only_on_their_own() {
        use Do::*;
        let shoot = Shoot(Want::Area);
        // Held down it takes one picture; the next press takes another.
        let once = [(VK_SNAPSHOT, true), (VK_SNAPSHOT, true), (VK_SNAPSHOT, false)];
        assert_eq!(play(&[once, once].concat(), false, true), [shoot, Eat, Eat, shoot, Eat, Eat]);
        // Win+Shift+S in either order; the menu does not open when Win is let go.
        for [a, b] in [[VK_LWIN, VK_SHIFT], [VK_SHIFT, VK_RWIN]] {
            assert_eq!(play(&[(a, true), (b, true), (VK_S, true), (VK_S, true), (VK_S, false), (b, false), (a, false)], false, true), [Pass, Pass, shoot, Eat, Eat, Pass, Pass]);
        }
        // Win+Print Screen asks for the whole screen; the menu does not open either.
        assert_eq!(play(&[(VK_LWIN, true), (VK_SNAPSHOT, true), (VK_SNAPSHOT, true), (VK_SNAPSHOT, false), (VK_LWIN, false)], false, true), [Pass, Shoot(Want::Screen), Eat, Eat, Pass]);
        // Windows' own Alt and Ctrl with Print Screen, and S as a letter or in other shortcuts.
        for with in [VK_MENU, VK_LWIN, VK_CONTROL, VK_SHIFT] {
            if with != VK_LWIN {
                assert_eq!(play(&[(with, true), (VK_SNAPSHOT, true), (VK_SNAPSHOT, false)], false, true), [Pass; 3]);
            }
            assert_eq!(play(&[(with, true), (VK_S, true), (VK_S, false)], false, true), [Pass; 3]);
        }
        assert_eq!(play(&[(VK_CONTROL, true), (VK_LWIN, true), (VK_SHIFT, true), (VK_S, true)], false, true), [Pass; 4]);
    }

    #[test]
    fn ctrl_esc_opens_once_and_plain_esc_is_left_alone() {
        use Do::*;
        assert_eq!(play(&[(VK_ESCAPE, true), (VK_ESCAPE, true), (VK_ESCAPE, false)], true, true), [OpenNow, Eat, Eat]);
        assert_eq!(play(&[(VK_ESCAPE, true), (VK_ESCAPE, false)], false, true), [Pass; 2]);
        assert_eq!(play(&[(VK_ESCAPE, true), (VK_ESCAPE, false)], true, false), [Pass; 2]);
    }
}
