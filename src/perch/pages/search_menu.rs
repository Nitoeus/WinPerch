//! Right click on a search result: what Windows' own search offers for it.

use super::search::How;
use super::*;
use crate::popup::{self, Row, Spot};
use crate::search::{Hit, Kind};
use crate::{actions, apps, clips, own};

const OPEN: usize = 1;
const ADMIN: usize = 2;
const REVEAL: usize = 3;
const COPY: usize = 4;
const DOCK: usize = 5;
const REMOVE: usize = 6;

impl App {
    pub(in crate::perch) fn result_menu(&mut self, i: usize) {
        let Some(h) = self.scene.hits.get(i).cloned() else { return };
        self.scene.picked = i;
        self.dirty = true;
        let pinned = apps::pinned(&h.target);
        match popup::ask(self.hwnd, rows(&h, pinned), Spot::cursor()) {
            OPEN => self.launch(i, How::Open),
            ADMIN => self.launch(i, How::Admin),
            REVEAL => self.launch(i, How::Reveal),
            // Stays open if the clipboard is busy: it can be tried again.
            COPY if clips::give_text(self.hwnd.0 as isize, &h.target) => {
                self.close(true);
                self.say('\u{E8C8}', i18n::t("shell.actions.path_copied"));
            }
            DOCK => apps::ask(if pinned == Some(true) { apps::Cmd::Unpin(h.target) } else { apps::Cmd::Pin(h.target) }),
            REMOVE => {
                sys::open("ms-settings:appsfeatures".into(), false);
                self.close(false);
            }
            _ => {}
        }
    }
}

/// `pinned`: is it on the dock; None if there is no dock.
fn rows(h: &Hit, pinned: Option<bool>) -> Vec<Row> {
    if h.kind == Kind::Answer {
        return vec![Row::new(OPEN, '\u{E8C8}', i18n::t("dock.start.host.copy"))];
    }
    let mut all = vec![Row::new(OPEN, '\u{E8E5}', i18n::t("dock.start.host.open")).note("Enter")];
    if actions::elevates(&h.target) {
        all.push(Row::new(ADMIN, '\u{E7EF}', i18n::t("dock.start.host.run_as_administrator")).note("Ctrl+Shift+Enter"));
    }
    match h.kind {
        Kind::File => {
            all.push(Row::new(REVEAL, '\u{E838}', i18n::t("dock.start.host.show_in_folder")).note("Ctrl+Enter"));
            all.push(Row::new(COPY, '\u{E8C8}', i18n::t("shell.actions.copy_path")));
        }
        Kind::App | Kind::Command if actions::file_of(&h.target).is_some() => all.push(Row::new(REVEAL, '\u{E838}', i18n::t("shell.actions.open_file_location"))),
        _ => {}
    }
    if h.kind == Kind::App {
        if let Some(on) = pinned {
            all.push(Row::line());
            all.push(if on { Row::new(DOCK, '\u{E77A}', i18n::t("dock.start.host.unpin_from_dock")) } else { Row::new(DOCK, '\u{E718}', i18n::t("dock.start.host.pin_to_dock")) });
        }
        // Our own programs come and go with WinPerch.
        if own::Own::of_target(&h.target).is_none() {
            all.push(Row::line());
            all.push(Row::new(REMOVE, '\u{E74D}', i18n::t("dock.start.host.uninstall")));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_offers_what_fits_it() {
        let cmd = format!("{}\\System32\\cmd.exe", sys::windows_dir());
        let count = |target: &str, kind: Kind, pinned| rows(&Hit { name: "a".into(), detail: String::new(), target: target.into(), kind, icon: None }, pinned).len();
        // Open, administrator, location, line, dock, line, uninstall.
        assert_eq!(count(&cmd, Kind::App, Some(false)), 7);
        assert_eq!(count(&cmd, Kind::App, None), 5);
        assert_eq!(count("winperch:notes", Kind::App, Some(true)), 3);
        assert_eq!((count("C:\\a.txt", Kind::File, Some(false)), count(&cmd, Kind::File, None)), (3, 4));
        assert_eq!(count(&format!("{cmd}\t/k ver"), Kind::Command, None), 3);
        assert_eq!((count("ms-settings:display", Kind::Setting, None), count("36", Kind::Answer, None)), (1, 1));
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn screens() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let cmd = format!("{}\\System32\\cmd.exe", sys::windows_dir());
        let hit = |target: &str, kind| Hit { name: String::new(), detail: String::new(), target: target.into(), kind, icon: None };
        popup::snapshot("menu-search-app", rows(&hit(&cmd, Kind::App), Some(false)), 1);
        popup::snapshot("menu-search-file", rows(&hit("C:\\a.txt", Kind::File), None), 0);
    }
}
