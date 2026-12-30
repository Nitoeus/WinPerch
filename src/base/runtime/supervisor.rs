//! Supervisor process: runs the perch and dock process, restarts it if it crashes or hangs. Brings back the
//! Windows taskbar every time that process exits. Also listens to the Win key for it.

use crate::{dock, log, own, perch, sys, taskbar, tools};
use std::collections::VecDeque;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const MUTEX: PCWSTR = w!("Local\\WinPerch.Supervisor");
const CHECK_MS: u32 = 10_000;
const MAX_MISSES: u32 = 3;
/// Exit code of a UI process that asks to be opened again (after a language change).
pub const REOPEN_CODE: i32 = 3;

/// What the settings of the perch began with up to 1.1.4.
const OLD_NAMES: &str = "island-";

static REOPEN: AtomicBool = AtomicBool::new(false);

/// Closes the UI cleanly; the supervisor opens it again at once.
pub fn reopen() {
    REOPEN.store(true, Ordering::Relaxed);
    unsafe {
        if let Ok(h) = FindWindowW(perch::CLASS, None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Was `reopen` called in this process?
pub fn reopen_asked() -> bool {
    REOPEN.load(Ordering::Relaxed)
}

pub fn run() {
    unsafe {
        let Ok(_mutex) = CreateMutexW(None, true, MUTEX) else { return };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }
    sys::rename_settings(OLD_NAMES, "perch-");
    // The dock is on at first launch; after that the user's choice applies.
    if !sys::settings_path().exists() {
        sys::set_setting(dock::SETTING, true);
    }
    // If the previous run was cut short, the taskbar may have stayed hidden.
    taskbar::restore();
    if tools::any_notes_on_desk() {
        own::start(&[own::NOTES_ON_DESK]);
    }
    dock::winkey::start();
    let me = std::process::id().to_string();
    let mut crashes = VecDeque::new();
    while let Some(mut child) = launch(&["--ui", &me]) {
        let closed = watch(&mut child);
        taskbar::restore();
        if closed {
            return;
        }
        std::thread::sleep(pause_after(&mut crashes, Instant::now()));
    }
}

/// Closes a running WinPerch and its programs cleanly; the installer and uninstaller use this. False if it stays open:
/// a program holds something the user does not want to lose. The perch and the dock go last, so they stay then too.
pub fn quit() -> bool {
    if !own::close_all() {
        return false;
    }
    unsafe {
        if let Ok(h) = FindWindowW(perch::CLASS, None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    let until = Instant::now() + Duration::from_secs(8);
    while running() {
        if Instant::now() > until {
            log::line("WinPerch did not close when it was asked to");
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    taskbar::restore();
    true
}

/// Is there a supervisor? It ends last.
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, MUTEX) }.map(|m| unsafe { CloseHandle(m) }).is_ok()
}

fn launch(args: &[&str]) -> Option<Child> {
    let child = std::env::current_exe().and_then(|exe| Command::new(exe).args(args).spawn());
    child.inspect_err(|e| log::line(&format!("{} could not start: {e}", args[0]))).ok()
}

/// Watches the process until it ends and kills it if it hangs. True if it exited on its own.
fn watch(child: &mut Child) -> bool {
    let mut misses = 0;
    while unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), CHECK_MS) } != WAIT_OBJECT_0 {
        // If the dock is off it has no window; if it is on, it must respond too.
        let fine = answers(child.id(), perch::CLASS) && (dock::find().is_none() || answers(child.id(), dock::CLASS));
        misses = if fine { 0 } else { misses + 1 };
        if misses >= MAX_MISSES {
            log::line("UI not responding, restarting");
            let _ = child.kill();
        }
    }
    match child.wait() {
        Ok(s) if s.success() => return true,
        Ok(s) if s.code() == Some(REOPEN_CODE) => {}
        Ok(s) => log::line(&format!("UI exited unexpectedly ({s}), reopening")),
        Err(e) => log::line(&format!("could not watch the UI: {e}")),
    }
    false
}

/// After 5 crashes in a minute it rests for half a minute, otherwise restarts at once.
fn pause_after(crashes: &mut VecDeque<Instant>, now: Instant) -> Duration {
    crashes.push_back(now);
    while crashes.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(60)) {
        crashes.pop_front();
    }
    if crashes.len() >= 5 { Duration::from_secs(30) } else { Duration::from_millis(250) }
}

/// Does the window process messages within 3 s? A window that does not exist yet also counts as "no".
fn answers(pid: u32, class: PCWSTR) -> bool {
    unsafe {
        let Ok(hwnd) = FindWindowW(class, None) else { return false };
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        owner == pid && SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, None).0 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rests_only_after_a_burst() {
        let mut c = VecDeque::new();
        let t = Instant::now();
        for i in 0..4 {
            assert_eq!(pause_after(&mut c, t + Duration::from_secs(i)), Duration::from_millis(250));
        }
        assert_eq!(pause_after(&mut c, t + Duration::from_secs(5)), Duration::from_secs(30));
        assert_eq!(pause_after(&mut c, t + Duration::from_secs(300)), Duration::from_millis(250));
    }
}
