//! Notes: one window with all of them and one for each that stands on the desktop. They live in one process, each on
//! a thread of its own, and share the notes; the process ends with the last window.

mod bell;
mod board;
mod ends;
mod paper;
mod pen;
mod sticky;
mod store;
mod text;
mod view;
mod writing;

use crate::own::{self, Own};
use crate::{focus, log, sys, window};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use store::Store;
pub use store::dir as notes_dir;
pub use view::Card;
#[cfg(test)]
pub use view::tests::cards;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// To every window of ours: a note was changed in another one.
const WM_CHANGED: u32 = WM_APP + 12;
/// To any of our windows: show the window with all the notes. lParam: note to open, 0 for none.
const WM_ALL: u32 = WM_APP + 13;

/// To every window of ours: another process has written a new note.
const WM_JOTTED: u32 = WM_APP + 14;

static STORE: Mutex<Option<Store>> = Mutex::new(None);
/// Windows that are open or opening.
static OPEN: Mutex<usize> = Mutex::new(0);
static CLOSED: Condvar = Condvar::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The shared notes. Must not be called again from inside.
fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    f(lock(&STORE).get_or_insert_default())
}

/// Tells the other windows; `me` already knows.
fn tell_others(me: HWND) {
    tell(WM_CHANGED, me);
}

fn tell(msg: u32, but: HWND) {
    for h in own::windows_of(Own::Notes.class()).chain(own::windows_of(own::STICKY)).filter(|h| *h != but) {
        unsafe {
            let _ = PostMessageW(Some(h), msg, WPARAM(0), LPARAM(0));
        }
    }
}

/// Saves a new note from another process. False if it could not be written.
pub fn jot(text: &str) -> bool {
    let done = store::jot(&store::dir(), text.trim(), sys::now());
    if done {
        tell(WM_JOTTED, HWND::default());
    }
    done
}

/// The notes changed last, as they are on the disk.
pub fn last_notes(most: usize) -> Vec<Card> {
    let now = sys::now();
    store::last(&store::dir(), most).iter().map(|n| Card::new(n, now)).collect()
}

/// First line of a note that is there. `dir`: folder of the notes.
pub fn note_title(dir: &std::path::Path, id: u64) -> Option<String> {
    store::title(dir, id)
}

/// Should notes be put on the desktop when WinPerch starts?
pub fn any_on_desk() -> bool {
    store::any_on_desk(&store::dir())
}

/// Opens the notes standing on the desktop and, with `all`, the window with all of them at this note (0: the last).
/// Returns when every window is closed, or at once if notes are already open.
pub fn run(all: Option<u64>) {
    let Some(mutex) = only_one(all) else { return };
    with(|s| *s = Store::load(&store::dir(), sys::now()));
    let on_desk: Vec<u64> = with(|s| s.notes.iter().filter(|n| n.desk.is_some() && n.deleted.is_none()).map(|n| n.id).collect());
    on_desk.into_iter().for_each(|id| open_sticky(id, false));
    if let Some(note) = all {
        open_board(note);
    }
    let mut open = lock(&OPEN);
    while *open > 0 {
        open = CLOSED.wait(open).unwrap_or_else(PoisonError::into_inner);
    }
    with(Store::save);
    unsafe {
        let _ = CloseHandle(mutex);
    }
}

/// Opens a text file in a window of its own; the notes have no part in it.
pub fn open_file(path: &std::path::Path) {
    if let Err(e) = window::run(own::TEXT_FILE, |h| Ok(Box::new(paper::Paper::new(h, path)?))) {
        super::failed(Own::Notes, &e);
    }
}

/// None if another process holds the notes; it is asked to show them.
fn only_one(all: Option<u64>) -> Option<HANDLE> {
    // The other one may be closing just now, or not have a window yet.
    for _ in 0..60 {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\WinPerch.Notes")).inspect_err(|e| log::line(&format!("could not open the notes: {e}"))).ok()?;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Some(mutex);
            }
            let _ = CloseHandle(mutex);
            let note = all?;
            let board = own::windows_of(Own::Notes.class()).next();
            if let Some(h) = board.filter(|_| note == 0) {
                focus::bring(h);
                // `bring` keeps trying for a moment on a thread of its own.
                std::thread::sleep(Duration::from_millis(400));
                return None;
            }
            if let Some(h) = board.or_else(|| own::windows_of(own::STICKY).next()) {
                // This process was started by the user, that one was not.
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(h), WM_ALL, WPARAM(0), LPARAM(note as isize));
                return None;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Counts a window as open for as long as it lives.
struct Counted;

impl Counted {
    fn new() -> Self {
        *lock(&OPEN) += 1;
        Self
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        *lock(&OPEN) -= 1;
        CLOSED.notify_all();
    }
}

/// Opens the window with all the notes, or brings it forward.
fn open_board(note: u64) {
    if let Some(h) = own::windows_of(Own::Notes.class()).next() {
        unsafe {
            let _ = PostMessageW(Some(h), WM_ALL, WPARAM(0), LPARAM(note as isize));
        }
        return;
    }
    let counted = Counted::new();
    std::thread::spawn(move || {
        let _counted = counted;
        if let Err(e) = window::run(Own::Notes.class(), |h| Ok(Box::new(board::Board::new(h, note)?))) {
            super::failed(Own::Notes, &e);
        }
    });
}

/// `front`: the user has just asked for it.
fn open_sticky(note: u64, front: bool) {
    let counted = Counted::new();
    std::thread::spawn(move || {
        let _counted = counted;
        if let Err(e) = window::run(own::STICKY, |h| Ok(Box::new(sticky::Sticky::new(h, note, front)?))) {
            log::line(&format!("could not put a note on the desktop: {e}"));
        }
    });
}
