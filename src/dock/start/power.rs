//! Locking, sleeping, restarting, shutting down and signing out.

use crate::{log, sys};
use std::os::windows::process::CommandExt;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;

/// Indices in `POWER`; signing out has no button in the start menu.
pub const SLEEP: usize = 1;
pub const RESTART: usize = 2;
pub const SHUT_DOWN: usize = 3;
pub const SIGN_OUT: usize = 4;

/// Does it at once, without asking.
pub fn now(what: usize) {
    let how: &[&str] = match what {
        SLEEP => {
            // The call does not return until the computer wakes.
            std::thread::spawn(|| unsafe { SetSuspendState(0, 0, 0) });
            return;
        }
        RESTART => &["/r", "/t", "0"],
        SHUT_DOWN => &["/s", "/hybrid", "/t", "0"],
        SIGN_OUT => &["/l"],
        _ => {
            unsafe {
                let _ = LockWorkStation();
            }
            return;
        }
    };
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = format!("{}\\System32\\shutdown.exe", sys::windows_dir());
    if let Err(e) = std::process::Command::new(exe).args(how).creation_flags(NO_WINDOW).spawn() {
        log::line(&format!("could not start shutdown: {e}"));
    }
}
