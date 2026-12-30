//! Our own text files: settings, lists and pins. Several threads and processes write them, so each change waits for
//! the one before it, and a file that cannot be read right now is never taken for an empty one.

use crate::log;
use std::io::{ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::w;

/// A backup or a virus scanner may hold a file for a moment: how often it is tried, and the pause in between.
const TRIES: usize = 6;
const PAUSE: Duration = Duration::from_millis(40);

/// Files that could not be read: they hold something nobody here has seen.
static UNSEEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn unseen() -> MutexGuard<'static, Vec<PathBuf>> {
    UNSEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the file holds; empty if there is none. A damaged letter spoils only itself. None if it cannot be read now.
pub fn read(path: &Path) -> Option<String> {
    let once = || match std::fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        done => done,
    };
    let known = stuck(path);
    // One known to be stuck is not waited for again.
    match if known { once() } else { patiently(once) } {
        Ok(bytes) => {
            unseen().retain(|p| p != path);
            Some(String::from_utf8_lossy(&bytes).trim_start_matches('\u{FEFF}').to_string())
        }
        Err(e) => {
            if !known {
                log::line(&format!("could not read {}: {e}", path.display()));
                unseen().push(path.into());
            }
            None
        }
    }
}

/// Could it not be read the last time?
pub fn stuck(path: &Path) -> bool {
    unseen().iter().any(|p| p == path)
}

/// What a file holds that could not be read before, if it can be by now.
pub fn missed(path: &Path) -> Option<String> {
    stuck(path).then(|| read(path)).flatten()
}

/// Puts `text` in place of what the file holds. False, with a line in the log, if it could not.
pub fn write(path: &Path, text: &str) -> bool {
    let _turn = Turn::wait();
    let done = set_aside(path).and_then(|_| replace(path, text.as_bytes()));
    done.inspect_err(|e| log::line(&format!("could not write {}: {e}", path.display()))).is_ok()
}

/// Changes a file in one turn: `f` gets all it holds and gives what takes its place. One that cannot be read now stays
/// as it is.
pub fn change(path: &Path, f: impl FnOnce(&str) -> String) -> bool {
    let _turn = Turn::wait();
    let Some(old) = read(path) else { return false };
    let new = f(&old);
    new == old || write(path, &new)
}

/// Written under another name first: if cut short, the old one stays intact.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    through(&path.with_extension("tmp"), path, bytes)
}

/// Same for a file of the user's own: no folder is made for it, and the half one gets a name nothing of theirs has.
pub fn put(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut half = path.as_os_str().to_owned();
    half.push(format!(".{}.part", std::process::id()));
    through(Path::new(&half), path, bytes)
}

fn through(half: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let fill = || {
        let mut file = std::fs::File::create(half)?;
        file.write_all(bytes)?;
        // Without this, a power cut may leave the new name with nothing in it.
        file.sync_all()
    };
    let done = fill().and_then(|_| patiently(|| std::fs::rename(half, path)));
    if done.is_err() {
        let _ = std::fs::remove_file(half);
    }
    done
}

/// A file that was never seen is not written over: it goes on under another name beside the new one.
fn set_aside(path: &Path) -> Result<()> {
    if !stuck(path) {
        return Ok(());
    }
    if path.exists() {
        let ending = path.extension().unwrap_or_default().to_string_lossy();
        let free = (1..).map(|n| path.with_extension(format!("old-{n}.{ending}"))).find(|p| !p.exists()).unwrap_or_default();
        std::fs::rename(path, &free)?;
        log::line(&format!("what could not be read is kept as {}", free.display()));
    }
    unseen().retain(|p| p != path);
    Ok(())
}

/// Tries again for a moment what another program may be in the way of.
pub fn patiently<T>(f: impl Fn() -> Result<T>) -> Result<T> {
    for _ in 1..TRIES {
        match f() {
            Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => std::thread::sleep(PAUSE),
            done => return done,
        }
    }
    f()
}

/// While it lives, no other thread or process of ours changes these files.
pub struct Turn(Option<HANDLE>);

impl Turn {
    pub fn wait() -> Self {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\WinPerch.Files")).ok();
            if let Some(m) = mutex {
                // If the other one hangs, going on is better than losing the change.
                WaitForSingleObject(m, 2000);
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
    use std::os::windows::fs::OpenOptionsExt;

    fn file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winperch-disk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("list.txt")
    }

    #[test]
    fn writers_wait_for_each_other() {
        let path = file("turn");
        std::thread::scope(|s| {
            for t in 0..4 {
                let path = &path;
                s.spawn(move || (0..25).for_each(|i| assert!(change(path, |old| format!("{old}{t}-{i}\n")))));
            }
        });
        let mut lines: Vec<String> = read(&path).unwrap().lines().map(String::from).collect();
        lines.sort();
        lines.dedup();
        assert_eq!(lines.len(), 100);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_damaged_letter_spoils_only_itself() {
        let path = file("letter");
        assert_eq!(read(&path).as_deref(), Some(""));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"\xEF\xBB\xBFone=1\ntwo=\xFF\nthree=3").unwrap();
        assert!(change(&path, |old| format!("{old}\nfour=4")));
        assert_eq!(read(&path).as_deref(), Some("one=1\ntwo=\u{FFFD}\nthree=3\nfour=4"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Another program holds the file and lets nobody read it.
    #[test]
    fn what_cannot_be_read_is_not_lost() {
        let path = file("held");
        assert!(write(&path, "old"));
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert!(read(&path).is_none() && !change(&path, |_| "gone".into()) && !write(&path, "new"));
        drop(held);
        // Still unseen: the new list goes beside it, not over it.
        assert!(write(&path, "new"));
        assert_eq!((read(&path).as_deref(), read(&path.with_extension("old-1.txt")).as_deref()), (Some("new"), Some("old")));
        // Seen again in time: it is simply changed.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert!(read(&path).is_none());
        drop(held);
        assert!(change(&path, |old| format!("{old}er")) && read(&path).as_deref() == Some("newer"));
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
