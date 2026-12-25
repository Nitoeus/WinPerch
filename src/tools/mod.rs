//! Programs with windows of their own: calculator, paint, notes, pictures, clock and screenshots. See `own` for how they are started.

mod calculator;
mod clock;
mod files;
mod frame;
mod lens;
mod notes;
mod paint;
mod parts;
mod pictures;
mod snip;

use crate::own::Own;
use crate::{focus, i18n, log, options, size, window};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, MB_ICONERROR, MessageBoxW};
use windows::core::HSTRING;

#[cfg(test)]
pub use notes::cards;
pub use notes::{Card, any_on_desk as any_notes_on_desk, jot, last_notes, note_title, notes_dir};

/// Opens only the notes that stand on the desktop.
pub fn put_notes_on_desk() {
    prepare(Own::Notes);
    notes::run(None);
}

fn prepare(tool: Own) {
    options::load();
    size::load();
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(tool.class());
    }
}

/// Runs until the window closes. `more`: the note the notes open at, or the text file or picture to open.
pub fn run(tool: Own, more: Option<&str>) {
    prepare(tool);
    if tool == Own::Notes {
        return match more.map(|m| (m, m.parse())) {
            Some((file, Err(_))) => notes::open_file(std::path::Path::new(file)),
            Some((_, Ok(note))) => notes::run(Some(note)),
            None => notes::run(Some(0)),
        };
    }
    let path = more.map(std::path::PathBuf::from);
    unsafe {
        // One of these is enough; there may be several drawings and pictures.
        if matches!(tool, Own::Calculator | Own::Clock | Own::Snip)
            && let Ok(h) = FindWindowW(tool.class(), None)
        {
            focus::bring(h);
            // `bring` keeps trying for a moment on a thread of its own.
            return std::thread::sleep(std::time::Duration::from_millis(400));
        }
    }
    let done = window::run(tool.class(), |hwnd| {
        Ok(match tool {
            Own::Calculator => Box::new(calculator::Calculator::new(hwnd)?) as Box<dyn window::Program>,
            Own::Clock => Box::new(clock::Clock::new(hwnd)?),
            Own::Snip => Box::new(snip::Snip::new(hwnd)?),
            Own::Pictures => Box::new(pictures::Pictures::new(hwnd, path)?),
            _ => Box::new(paint::Paint::new(hwnd, path)?),
        })
    });
    if let Err(e) = done {
        failed(tool, &e);
    }
}

fn failed(tool: Own, e: &windows::core::Error) {
    log::line(&format!("{tool:?} could not run: {e}"));
    unsafe { MessageBoxW(None, &HSTRING::from(i18n::t("tools.couldnt_open")), &HSTRING::from(tool.name()), MB_ICONERROR) };
}
