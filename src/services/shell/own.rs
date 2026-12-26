//! Programs that come with WinPerch. Each runs from the same exe in a process of its own: while closed it takes no
//! memory, and trouble in one does not reach the dock. The start menu, search and dock show them like any app.

use crate::image::{self, Pixels};
use crate::{commands, i18n, log, sys};
use std::process::Command;
use std::sync::Arc;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, PostMessageW, WM_CLOSE};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Own {
    Calculator,
    Paint,
    Notes,
    Pictures,
    Clock,
    Snip,
}

pub const ALL: [Own; 6] = [Own::Calculator, Own::Paint, Own::Notes, Own::Pictures, Own::Clock, Own::Snip];

/// Class of the window of a note that stands on the desktop.
pub const STICKY: PCWSTR = w!("WinPerch.Note");
/// Class of the window of a text file, which belongs to the notes.
pub const TEXT_FILE: PCWSTR = w!("WinPerch.TextFile");
/// What the exe is started with to open only those.
pub const NOTES_ON_DESK: &str = "--notes-on-desk";

impl Own {
    /// What the dock and start menu keep for it, in place of a path.
    pub fn target(self) -> &'static str {
        match self {
            Own::Calculator => "winperch:calculator",
            Own::Paint => "winperch:paint",
            Own::Notes => "winperch:notes",
            Own::Pictures => "winperch:pictures",
            Own::Clock => "winperch:clock",
            Own::Snip => "winperch:snip",
        }
    }

    /// What the exe is started with.
    pub fn option(self) -> &'static str {
        match self {
            Own::Calculator => "--calculator",
            Own::Paint => "--paint",
            // With the id of a note, or a text file from Explorer.
            Own::Notes => "--notes",
            // Explorer starts it so too, with a picture: see installer.iss.
            Own::Pictures => "--pictures",
            Own::Clock => "--clock",
            Own::Snip => "--snip",
        }
    }

    /// Class of its window; also its id in the Windows taskbar.
    pub fn class(self) -> PCWSTR {
        match self {
            Own::Calculator => w!("WinPerch.Calculator"),
            Own::Paint => w!("WinPerch.Paint"),
            Own::Notes => w!("WinPerch.Notes"),
            Own::Pictures => w!("WinPerch.Pictures"),
            Own::Clock => w!("WinPerch.Clock"),
            Own::Snip => w!("WinPerch.Snip"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Own::Calculator => i18n::t("shell.own.calculator"),
            Own::Paint => i18n::t("shell.own.paint"),
            Own::Notes => i18n::t("shell.own.notes"),
            Own::Pictures => i18n::t("shell.own.pictures"),
            Own::Clock => i18n::t("shell.own.clock"),
            Own::Snip => i18n::t("shell.own.snip"),
        }
    }

    /// Its name where it stands among the others only.
    pub fn short_name(self) -> &'static str {
        self.name().trim_start_matches("WinPerch ")
    }

    /// Everything the search finds it by.
    pub fn words(self) -> String {
        let more = match self {
            Own::Calculator => i18n::t("shell.own.calculator_words"),
            Own::Paint => i18n::t("shell.own.paint_words"),
            Own::Notes => i18n::t("shell.own.notes_words"),
            Own::Pictures => i18n::t("shell.own.pictures_words"),
            Own::Clock => i18n::t("shell.own.clock_words"),
            Own::Snip => i18n::t("shell.own.snip_words"),
        };
        format!("{} {more}", self.name())
    }

    pub fn icon(self, side: u32) -> Option<Arc<Pixels>> {
        let png: &[u8] = match self {
            Own::Calculator => include_bytes!("../../../assets/calculator.png"),
            Own::Paint => include_bytes!("../../../assets/paint.png"),
            Own::Notes => include_bytes!("../../../assets/notes.png"),
            Own::Pictures => include_bytes!("../../../assets/pictures.png"),
            Own::Clock => include_bytes!("../../../assets/clock.png"),
            Own::Snip => include_bytes!("../../../assets/snip.png"),
        };
        image::decode_square(png, side).inspect_err(|e| log::line(&format!("could not read the icon of {self:?}: {e}"))).ok()
    }

    pub fn of_target(target: &str) -> Option<Self> {
        ALL.into_iter().find(|o| o.target() == target)
    }

    pub fn of_option(option: &str) -> Option<Self> {
        ALL.into_iter().find(|o| o.option() == option)
    }

    pub fn of_class(class: &str) -> Option<Self> {
        let is = |c: PCWSTR| unsafe { c.to_string() }.is_ok_and(|c| c == class);
        ALL.into_iter().find(|o| is(o.class())).or_else(|| is(TEXT_FILE).then_some(Own::Notes))
    }
}

/// Top-level windows of a class.
pub fn windows_of(class: PCWSTR) -> impl Iterator<Item = HWND> {
    let mut last = None;
    std::iter::from_fn(move || {
        last = unsafe { FindWindowExW(None, last, class, None) }.ok();
        last
    })
}

fn windows() -> impl Iterator<Item = HWND> {
    ALL.into_iter().map(Own::class).chain([STICKY, TEXT_FILE]).flat_map(windows_of)
}

/// Starts this exe once more.
pub fn start(args: &[&str]) {
    if let Err(e) = std::env::current_exe().and_then(|exe| Command::new(exe).args(args).spawn()) {
        log::line(&format!("could not open {args:?}: {e}"));
    }
}

/// Opens this note in the notes.
pub fn open_note(id: u64) {
    start(&[Own::Notes.option(), &id.to_string()]);
}

/// Opens this picture in paint.
pub fn paint(path: &std::path::Path) {
    start(&[Own::Paint.option(), &path.to_string_lossy()]);
}

/// Opens one of these, a command or anything else.
pub fn launch(target: String) {
    if let Some(o) = Own::of_target(&target) {
        return start(&[o.option()]);
    }
    if let (file, Some(options)) = commands::parts(&target) {
        return sys::run(file.into(), options.into(), false);
    }
    sys::open(target, false);
}

/// Asks their windows to close; one with something unsaved asks the user first.
pub fn close_all() {
    for h in windows() {
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn any_open() -> bool {
    windows().next().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_found_by_what_names_it() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        for o in ALL {
            let class = unsafe { o.class().to_string() }.unwrap();
            assert_eq!([Own::of_target(o.target()), Own::of_option(o.option()), Own::of_class(&class)], [Some(o); 3]);
            let icon = o.icon(48).unwrap();
            // Round corners: see-through at the corner, solid in the middle.
            assert!(icon.bgra[3] == 0 && icon.bgra[(24 * 48 + 24) * 4 + 3] == 255);
        }
        assert_eq!(Own::of_class("WinPerch.TextFile"), Some(Own::Notes));
        assert_eq!((Own::of_target("winperch"), Own::of_option("--ui")), (None, None));
    }
}
