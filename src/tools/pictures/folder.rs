//! The pictures standing beside the open one, and reading them without holding the window up.

use crate::tools::files;
use std::fs::DirEntry;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{HSTRING, Result};

/// A picture has been read.
pub const WM_READ: u32 = WM_APP + 11;

pub type Raw = (u32, u32, Vec<u8>);

/// The pictures of the folder that is open.
#[derive(Default)]
pub struct Folder {
    pub all: Vec<PathBuf>,
    /// When something was last added to it or taken away.
    changed: Option<SystemTime>,
}

impl Folder {
    /// Lists the folder of a picture, but not again as long as nothing has changed in it.
    pub fn look(&mut self, path: &Path) {
        let changed = path.parent().and_then(|d| std::fs::metadata(d).ok()?.modified().ok());
        if changed.is_none() || changed != self.changed || !self.all.iter().any(|p| p == path) {
            (self.all, self.changed) = (beside(path), changed);
        }
    }

    /// The place of a picture in it.
    pub fn place(&self, path: &Path) -> usize {
        self.all.iter().position(|p| p == path).unwrap_or(0)
    }
}

/// Explorer's own folder entry tells it; only a link has to be followed.
fn is_file(e: &DirEntry) -> bool {
    e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink() && e.path().is_file())
}

/// All pictures of a folder in the order Explorer shows names: "2" before "10".
fn beside(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else { return vec![path.into()] };
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(HSTRING, PathBuf)> = entries.filter(|e| files::is_picture(Path::new(&e.file_name())) && is_file(e)).map(|e| (e.file_name().into(), e.path())).collect();
    if !all.iter().any(|(_, p)| p == path) {
        all.push((path.file_name().unwrap_or_default().into(), path.into()));
    }
    all.sort_by(|a, b| unsafe { StrCmpLogicalW(&a.0, &b.0) }.cmp(&0));
    all.into_iter().map(|a| a.1).collect()
}

/// Reads pictures on a thread of its own.
pub struct Reader {
    ask: Sender<Vec<PathBuf>>,
    pub got: Receiver<(PathBuf, Result<Raw>)>,
}

impl Reader {
    /// `hwnd` gets a `WM_READ` for each.
    pub fn start(hwnd: HWND) -> Self {
        let ((ask, asked), (done, got)) = (channel::<Vec<PathBuf>>(), channel());
        let hwnd = hwnd.0 as isize;
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let mut next = None;
            while let Some(list) = next.take().or_else(|| asked.recv().ok()) {
                for path in list {
                    // Moved on meanwhile: only the last wish counts.
                    next = asked.try_iter().last();
                    if next.is_some() {
                        break;
                    }
                    let read = files::read(&path);
                    if done.send((path, read)).is_err() {
                        return;
                    }
                    unsafe {
                        let _ = PostMessageW(Some(HWND(hwnd as _)), WM_READ, WPARAM(0), LPARAM(0));
                    }
                }
            }
        });
        Self { ask, got }
    }

    /// Reads these in order; what was asked before and not begun is dropped.
    pub fn read(&self, all: Vec<PathBuf>) {
        let _ = self.ask.send(all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_stand_in_the_order_of_explorer() {
        let dir = std::env::temp_dir().join(format!("winperch-folder-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("alt.png")).unwrap();
        for n in ["10.jpg", "2.PNG", "not.txt", "1.webp"] {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        let names = |p: &str| beside(&dir.join(p)).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(names("2.PNG"), ["1.webp", "2.PNG", "10.jpg"]);
        // One with an unusual ending still has its place.
        assert_eq!(names("not.txt"), ["1.webp", "2.PNG", "10.jpg", "not.txt"]);
        // One that comes later is found, one that goes is gone.
        let (mut f, open) = (Folder::default(), dir.join("2.PNG"));
        f.look(&open);
        assert_eq!((f.all.len(), f.place(&open)), (3, 1));
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(dir.join("1.png"), b"").unwrap();
        f.look(&open);
        assert_eq!((f.all.len(), f.place(&open)), (4, 2));
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::remove_file(dir.join("1.png")).unwrap();
        f.look(&open);
        assert_eq!((f.all.len(), f.place(&open)), (3, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
