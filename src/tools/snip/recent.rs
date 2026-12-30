//! The latest pictures of the screenshots folder, and making them small without holding the window up.

use crate::image::Pixels;
use crate::shot;
use crate::tools::files;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// A small picture is ready.
pub const WM_LOOK: u32 = WM_APP + 11;
/// Box a small picture fits in: sharp on the stage of a screen at 150%.
const ROOM: (u32, u32) = (1080, 390);

/// A file as it was when it was last written.
#[derive(Clone, PartialEq, Debug)]
pub struct File {
    pub path: PathBuf,
    pub written: SystemTime,
}

#[derive(Clone)]
pub enum Look {
    Reading,
    Failed,
    Ready(Arc<Pixels>),
}

/// The last `n` pictures of a folder, newest first. Those kept only in the cloud are left out: reading would download
/// them.
pub fn newest(dir: &Path, n: usize) -> Vec<File> {
    let away = (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS).0;
    let one = |e: std::fs::DirEntry| {
        let (path, about) = (e.path(), e.metadata().ok()?);
        (about.is_file() && files::is_picture(&path) && about.file_attributes() & away == 0).then_some(File { path, written: about.modified().ok()? })
    };
    let mut all: Vec<File> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(one).collect();
    all.sort_by(|a, b| (b.written, &b.path).cmp(&(a.written, &a.path)));
    all.truncate(n);
    all
}

/// Makes pictures small on a thread of its own.
pub struct Reader {
    ask: Sender<File>,
    pub got: Receiver<(File, Look)>,
}

impl Reader {
    /// `hwnd` gets a `WM_LOOK` for each.
    pub fn start(hwnd: HWND) -> Self {
        let ((ask, asked), (done, got)) = (channel::<File>(), channel());
        let hwnd = hwnd.0 as isize;
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            for file in asked {
                let look = files::read_opaque(&file.path).map_or(Look::Failed, |(w, h, px)| Look::Ready(shot::small(w, h, &px, ROOM)));
                if done.send((file, look)).is_err() {
                    return;
                }
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as _)), WM_LOOK, WPARAM(0), LPARAM(0));
                }
            }
        });
        Self { ask, got }
    }

    pub fn read(&self, file: File) {
        let _ = self.ask.send(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_newest_pictures_come_first() {
        let dir = std::env::temp_dir().join(format!("winperch-recent-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.png")).unwrap();
        for (age, name) in [(30, "old.png"), (10, "new.jpg"), (20, "middle.PNG"), (5, "notes.txt")] {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
        }
        let names = |n| newest(&dir, n).iter().map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(names(9), ["new.jpg", "middle.PNG", "old.png"]);
        assert_eq!(names(2), ["new.jpg", "middle.PNG"]);
        assert!(newest(&dir.join("none"), 9).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
