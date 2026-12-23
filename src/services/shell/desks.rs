//! Virtual desktops. Windows keeps the list and the current one in the registry; changes are heard from there.
//! It offers no documented way to switch, so its own shortcuts are pressed.

use crate::service::{News, Outbox, spawn};
use crate::{keys, log, reg};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, INFINITE, WaitForMultipleObjects};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::core::{Error, HSTRING, Result, w};

const EXPLORER: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer";
/// How long a switch may take before it counts as failed.
const PATIENCE: Duration = Duration::from_millis(1200);

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// Names given by the user; empty if none was given.
    pub names: Vec<String>,
    pub now: usize,
}

impl Default for State {
    /// Until a second desktop is made Windows writes nothing: there is one.
    fn default() -> Self {
        Self { names: vec![String::new()], now: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Go(usize),
    New,
    /// Closes the current one; its windows move to the neighbour.
    Close,
    /// Windows' own overview of desktops and windows.
    View,
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("desktops", move || watch(&out));
    spawn("desktop switching", move || {
        while let Ok(cmd) = rx.recv() {
            // Clicks piled up during a switch: only the last one matters.
            let cmd = rx.try_iter().last().unwrap_or(cmd);
            let done = match cmd {
                Cmd::Go(to) => go(to, || read().now, press_arrow),
                Cmd::New => keys::chord(&[VK_CONTROL, VK_LWIN, VK_D]),
                Cmd::Close => keys::chord(&[VK_CONTROL, VK_LWIN, VK_F4]),
                Cmd::View => keys::chord(&[VK_LWIN, VK_TAB]),
            };
            if !done {
                log::line(&format!("Windows did not carry out the desktop command: {cmd:?}"));
            }
        }
        Ok(())
    });
}

fn press_arrow(right: bool) -> bool {
    keys::chord(&[VK_CONTROL, VK_LWIN, if right { VK_RIGHT } else { VK_LEFT }])
}

/// Presses the arrow one step at a time and looks where it got: a missed key does not end on the wrong desktop.
fn go(to: usize, now: impl Fn() -> usize, press: impl Fn(bool) -> bool) -> bool {
    let mut at = now();
    while at != to {
        if !press(to > at) {
            return false;
        }
        let until = Instant::now() + PATIENCE;
        let next = loop {
            std::thread::sleep(Duration::from_millis(15));
            match now() {
                n if n != at => break n,
                _ if Instant::now() > until => return false,
                _ => {}
            }
        };
        // Someone else is switching too: theirs wins.
        if next.abs_diff(to) >= at.abs_diff(to) {
            return false;
        }
        at = next;
    }
    true
}

fn session_key() -> String {
    let mut session = 0;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut session);
    }
    format!("{EXPLORER}\\SessionInfo\\{session}\\VirtualDesktops")
}

fn read() -> State {
    let (main, session) = (HSTRING::from(format!("{EXPLORER}\\VirtualDesktops")), HSTRING::from(session_key()));
    // Newer versions of Windows keep both in the first, older ones the current one in the second.
    let get = |name| reg::bytes(&main, name).or_else(|| reg::bytes(&session, name)).unwrap_or_default();
    let name = |id: &[u8; 16]| reg::text(&HSTRING::from(format!("{EXPLORER}\\VirtualDesktops\\Desktops\\{}", braces(id))), w!("Name")).unwrap_or_default();
    state(&get(w!("VirtualDesktopIDs")), &get(w!("CurrentVirtualDesktop")), name)
}

/// `ids`: 16 bytes per desktop, side by side.
fn state(ids: &[u8], current: &[u8], name: impl Fn(&[u8; 16]) -> String) -> State {
    let (all, _) = ids.as_chunks::<16>();
    if all.is_empty() {
        return State::default();
    }
    State { names: all.iter().map(name).collect(), now: all.iter().position(|id| id == current).unwrap_or(0) }
}

/// The way the registry writes an id: the first three parts are stored byte-reversed.
fn braces(id: &[u8; 16]) -> String {
    let g = windows::core::GUID::from_values(
        u32::from_le_bytes([id[0], id[1], id[2], id[3]]),
        u16::from_le_bytes([id[4], id[5]]),
        u16::from_le_bytes([id[6], id[7]]),
        [id[8], id[9], id[10], id[11], id[12], id[13], id[14], id[15]],
    );
    format!("{{{g:?}}}")
}

/// A registry key whose changes set an event.
struct Ear {
    key: HKEY,
    event: HANDLE,
}

impl Ear {
    fn new(path: &str) -> Result<Self> {
        unsafe {
            let mut key = HKEY::default();
            RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_NOTIFY, &mut key).ok()?;
            match CreateEventW(None, false, false, None) {
                Ok(event) => Ok(Self { key, event }),
                Err(e) => {
                    let _ = RegCloseKey(key);
                    Err(e)
                }
            }
        }
    }

    /// Hears a single change; asked again after each.
    fn listen(&self) -> Result<()> {
        unsafe { RegNotifyChangeKeyValue(self.key, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(self.event), true).ok() }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}

fn watch(out: &Outbox) -> Result<()> {
    let mut ears = vec![Ear::new(&format!("{EXPLORER}\\VirtualDesktops"))?];
    ears.extend(Ear::new(&session_key()));
    let events: Vec<HANDLE> = ears.iter().map(|e| e.event).collect();
    ears.iter().try_for_each(Ear::listen)?;
    let mut last = None;
    loop {
        let now = read();
        if last.as_ref() != Some(&now) {
            if !out.send(News::Desktops(now.clone())) {
                return Ok(());
            }
            last = Some(now);
        }
        let heard = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
        if heard == WAIT_FAILED {
            return Err(Error::from_thread());
        }
        // Asked again before reading: a change in between is not missed.
        if let Some(e) = ears.get(heard.0 as usize) {
            e.listen()?;
        }
        // Windows writes the list and the current one separately.
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn list_and_current_are_read_from_bytes() {
        let (a, b, c) = ([1u8; 16], [2u8; 16], [3u8; 16]);
        let name = |id: &[u8; 16]| if id[0] == 2 { "İş".to_string() } else { String::new() };
        let s = state(&[a, b, c].concat(), &b, name);
        assert_eq!(s, State { names: vec!["".into(), "İş".into(), "".into()], now: 1 });
        // Nothing written, or an unknown current one.
        assert_eq!(state(&[], &[], name), State::default());
        assert_eq!(state(&[a, b].concat(), &[9; 16], name).now, 0);
        assert_eq!(state(&a[..7], &a, name), State::default());
    }

    #[test]
    fn ids_are_written_like_the_registry_does() {
        let id = [0x8D, 0x00, 0xB2, 0xB5, 0x32, 0x0F, 0xC8, 0x4D, 0xBD, 0xA6, 0xDB, 0x59, 0xD0, 0x0B, 0xA6, 0xB7];
        assert_eq!(braces(&id), "{B5B2008D-0F32-4DC8-BDA6-DB59D00BA6B7}");
    }

    #[test]
    fn switching_goes_step_by_step_and_stops_if_nothing_moves() {
        let (at, presses) = (Cell::new(0usize), Cell::new(0));
        let press = |right: bool| {
            presses.set(presses.get() + 1);
            at.set(if right { at.get() + 1 } else { at.get() - 1 });
            true
        };
        assert!(go(3, || at.get(), press) && at.get() == 3 && presses.get() == 3);
        assert!(go(1, || at.get(), press) && at.get() == 1 && presses.get() == 5);
        assert!(go(1, || at.get(), press) && presses.get() == 5);
        assert!(!go(2, || at.get(), |_| false));
        assert!(!go(2, || at.get(), |_| true));
        // Thrown the other way by someone else.
        assert!(!go(3, || at.get(), |_| { at.set(0); true }));
    }

    #[test]
    fn this_computer_has_at_least_one_desktop() {
        let s = read();
        assert!(s.now < s.names.len());
    }
}
