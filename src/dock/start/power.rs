//! Locking, sleeping, restarting, shutting down and signing out.

use crate::popup::Row;
use crate::{i18n, log, sys};
use std::os::windows::process::CommandExt;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;

pub const LOCK: usize = 0;
pub const SLEEP: usize = 1;
pub const RESTART: usize = 2;
pub const SHUT_DOWN: usize = 3;
pub const SIGN_OUT: usize = 4;

/// (icon, text key), by the numbers above.
const NAMES: [(char, &str); 5] = [
    ('\u{E72E}', "dock.start.power.lock"),
    ('\u{E708}', "dock.start.power.sleep"),
    ('\u{E777}', "dock.start.power.restart"),
    ('\u{E7E8}', "dock.start.power.shut_down"),
    ('\u{F3B1}', "dock.system.sign_out"),
];

/// Its row in a menu.
pub fn row(id: usize, what: usize) -> Row {
    let (icon, name) = NAMES[what];
    Row::new(id, icon, i18n::t(name))
}

/// The menu of the power button. What was picked there is the row's number less one.
pub fn rows() -> Vec<Row> {
    let row = |what| row(what + 1, what);
    vec![row(LOCK), row(SLEEP), Row::line(), row(RESTART), row(SHUT_DOWN)]
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_leave_has_its_name() {
        for (_, name) in NAMES {
            assert_ne!(i18n::t(name), name);
        }
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn screens() {
        crate::popup::snapshot("menu-power", rows(), 1);
    }
}
