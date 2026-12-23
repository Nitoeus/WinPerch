//! The pictures standing beside the open one, and reading them without holding the window up.

use crate::tools::files;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{HSTRING, Result};

/// A picture has been read.
pub const WM_READ: u32 = WM_APP + 11;

pub type Raw = (u32, u32, Vec<u8>);

/// All pictures of a folder in the order Explorer shows names: "2" before "10".
pub fn beside(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else { return vec![path.into()] };
    let mut all: Vec<(HSTRING, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| files::is_picture(p) && p.is_file()).map(|p| (p.file_name().unwrap_or_default().into(), p)).collect();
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
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
