//! Times at which the perch reminds of a note. The notes set them, the perch takes them off once told; after
//! either writes, the others read them again.

use crate::own::{self, Own};
use crate::{log, perch, sys};
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::w;

/// The reminders on the disk have changed.
pub const WM_REMINDERS: u32 = WM_APP + 10;
const LIST: &str = "reminders.list";
/// Told this much later (the computer was off or asleep), it is called missed.
pub const LATE: i64 = 10 * 60;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reminder {
    pub note: u64,
    /// Local time, seconds since 1970.
    pub due: i64,
}

/// `dir`: folder of the notes.
pub fn load(dir: &Path) -> Vec<Reminder> {
    let read = |line: &str| {
        let (note, due) = line.split_once(' ')?;
        Some(Reminder { note: note.parse().ok()?, due: due.parse().ok()? })
    };
    std::fs::read_to_string(dir.join(LIST)).unwrap_or_default().lines().filter_map(read).collect()
}

/// Sets the time of a note, or takes it off. A note has one at most.
pub fn put(dir: &Path, note: u64, due: Option<i64>) {
    let _turn = Turn::wait();
    let mut all = load(dir);
    let old = all.clone();
    all.retain(|r| r.note != note);
    all.extend(due.map(|due| Reminder { note, due }));
    if all == old {
        return;
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        return log::line(&format!("could not save the reminders: {e}"));
    }
    sys::write_safely(&dir.join(LIST), &all.iter().map(|r| format!("{} {}\n", r.note, r.due)).collect::<String>());
}

pub fn next(all: &[Reminder]) -> Option<Reminder> {
    all.iter().min_by_key(|r| r.due).copied()
}

/// Tells the perch and the windows of the notes.
pub fn tell() {
    for h in [perch::CLASS, Own::Notes.class(), own::STICKY].into_iter().flat_map(own::windows_of) {
        unsafe {
            let _ = PostMessageW(Some(h), WM_REMINDERS, WPARAM(0), LPARAM(0));
        }
    }
}

/// Only one process at a time reads and writes the list.
struct Turn(Option<HANDLE>);

impl Turn {
    fn wait() -> Self {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\WinPerch.Reminders")).ok();
            if let Some(m) = mutex {
                // If the other one hangs, going on is better than losing the reminder.
                WaitForSingleObject(m, 1000);
            }
            Self(mutex)
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(m) = self.0 {
            unsafe {
                let _ = ReleaseMutex(m);
                let _ = CloseHandle(m);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_has_one_time_and_loses_it() {
        let dir = std::env::temp_dir().join(format!("winperch-reminders-{}", std::process::id()));
        assert!(load(&dir).is_empty() && next(&[]).is_none());
        put(&dir, 7, None);
        assert!(!dir.exists());
        put(&dir, 7, Some(500));
        put(&dir, 8, Some(300));
        put(&dir, 7, Some(400));
        assert_eq!((load(&dir).len(), next(&load(&dir))), (2, Some(Reminder { note: 8, due: 300 })));
        put(&dir, 8, None);
        assert_eq!(load(&dir), [Reminder { note: 7, due: 400 }]);
        std::fs::write(dir.join(LIST), "x\n7 a\n9 5\n").unwrap();
        assert_eq!(load(&dir), [Reminder { note: 9, due: 5 }]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two programs writing at once lose nothing.
    #[test]
    fn writers_wait_for_each_other() {
        let dir = std::env::temp_dir().join(format!("winperch-reminders-two-{}", std::process::id()));
        std::thread::scope(|s| {
            (0..4).for_each(|t| _ = s.spawn({ let dir = &dir; move || (0..10).for_each(|i| put(dir, t * 100 + i, Some(1))) }));
        });
        assert_eq!(load(&dir).len(), 40);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}