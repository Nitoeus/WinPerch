//! Context menus: dock, app and folder menus.

use super::system_menu::{TASKS, TASKS_ICON};
use super::*;
use crate::{actions, ending};

impl Dock {
    /// Where the context menu goes: just above the bar. Without `item`, in line with the cursor.
    pub(super) fn above(&self, item: Option<Item>) -> Spot {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        let l = self.layout();
        if let Some(i) = item {
            p.x = self.screen.left + (l.middle(i) * self.scale) as i32;
        }
        p.y = self.screen.bottom - ((CANVAS_H - l.bar.y + 8.0) * self.scale) as i32;
        Spot::Above(p)
    }

    /// Above the app if it is on the bar, above the cursor if it is inside an open folder.
    pub(super) fn above_app(&self, target: &str) -> Spot {
        if let Some(i) = self.scene.apps.iter().position(|a| a.target == target) {
            return self.above(Some(Item::App(i)));
        }
        let (Spot::At(p) | Spot::Above(p)) = Spot::cursor();
        Spot::Above(POINT { y: p.y - (10.0 * self.scale) as i32, ..p })
    }

    /// Right click on an empty part of the dock.
    pub(super) fn settings_menu(&mut self) {
        let rows = vec![
            Row::new(4, TASKS_ICON, i18n::t("perch.pages.stats.task_manager")).note("Ctrl+Shift+Esc"),
            Row::line(),
            Row::new(1, '\u{E713}', i18n::t("dock.menus.winperch_settings")),
            Row::new(3, '\u{E8D6}', i18n::t("perch.pages.settings.sound_bars")),
            Row::new(2, '\u{E771}', i18n::t("dock.menus.customise_the_start_menu")),
        ];
        match popup::ask(self.hwnd, rows, self.above(None)) {
            4 => open(TASKS),
            1 => window::tell(perch::CLASS, WM_SETTINGS, 0),
            2 => self.customise_menu(),
            3 => window::tell(perch::CLASS, WM_SETTINGS, 2),
            _ => {}
        }
    }

    pub(super) fn folder_menu(&mut self, a: apps::App) {
        let rows = vec![
            Row::new(1, '\u{E838}', i18n::t("dock.menus.open")),
            Row::new(2, '\u{E8AC}', i18n::t("dock.menus.rename")),
            Row::line(),
            Row::new(3, '\u{ECC9}', i18n::t("dock.menus.ungroup")),
        ];
        let picked = popup::ask(self.hwnd, rows, self.above_app(&a.target));
        self.set_hover(None, None);
        match picked {
            3 => drop(self.wires.apps.send(apps::Cmd::Ungroup(a.target))),
            1 | 2 => {
                if !self.scene.shows(&a.target) {
                    self.open_folder(a);
                }
                if picked == 2 {
                    self.start_naming();
                }
            }
            _ => {}
        }
    }

    /// `inside`: opened from a folder panel.
    pub(super) fn menu(&mut self, a: apps::App, inside: bool) {
        if a.is_folder() {
            return self.folder_menu(a);
        }
        const NEW: usize = 1;
        const PIN: usize = 2;
        const CLOSE: usize = 3;
        const WINDOWS: usize = 10;
        const TAKE_OUT: usize = 4;
        const NEW_FOLDER: usize = 5;
        const ADMIN: usize = 6;
        const END: usize = 7;
        const FOLDERS: usize = 30;
        const JUMP: usize = 100;
        let folders: Vec<(String, String)> = self.scene.apps.iter().filter(|f| f.is_folder() && !f.full() && !f.inside.iter().any(|x| x.target == a.target)).take(JUMP - FOLDERS).map(|f| (f.target.clone(), f.name.clone())).collect();
        let mut groups = jump::load(a.ids.clone(), a.exe.clone());
        let mut rows = Vec::new();
        let mut id = JUMP;
        for group in &groups {
            rows.push(Row::title(&group.title));
            for e in &group.entries {
                rows.push(Row::new(id, e.icon(), &e.name));
                id += 1;
            }
            rows.push(Row::line());
        }
        for (n, h) in a.windows.iter().take(12).enumerate() {
            let mut title = [0u16; 120];
            let len = unsafe { GetWindowTextW(HWND(*h as _), &mut title) } as usize;
            rows.push(Row::new(WINDOWS + n, '\u{E737}', &String::from_utf16_lossy(&title[..len])).picture(a.icon.clone()));
        }
        if !a.windows.is_empty() {
            rows.push(Row::line());
        }
        rows.push(if a.windows.is_empty() { Row::new(NEW, '\u{E8E5}', i18n::t("dock.menus.open")) } else { Row::new(NEW, '\u{E8A7}', i18n::t("dock.menus.new_window")) });
        if actions::elevates(&a.target) {
            rows.push(Row::new(ADMIN, '\u{E7EF}', i18n::t("dock.start.host.run_as_administrator")));
        }
        rows.push(if a.pinned { Row::new(PIN, '\u{E77A}', i18n::t("dock.menus.unpin")) } else { Row::new(PIN, '\u{E718}', i18n::t("dock.menus.pin_to_dock")) });
        if inside {
            rows.push(Row::new(TAKE_OUT, '\u{E74A}', i18n::t("dock.menus.take_out_of_folder")));
        }
        let into = folders.iter().enumerate().map(|(n, (_, name))| (FOLDERS + n, name.clone())).collect();
        rows.push(into_folder(into, NEW_FOLDER));
        if !a.windows.is_empty() {
            rows.push(Row::line());
            rows.push(Row::new(CLOSE, '\u{E8BB}', if a.windows.len() == 1 { i18n::t("dock.menus.close") } else { i18n::t("dock.menus.close_all_windows") }));
        }
        let processes = ending::processes(&a.windows);
        if !processes.is_empty() {
            // A second step instead of a question: what is not saved is lost.
            let sure = vec![Row::title(i18n::t("dock.menus.unsaved_work_is_lost")), Row::new(END, '\u{E711}', i18n::t("dock.menus.end_now"))];
            rows.push(Row::more('\u{E711}', i18n::t("dock.menus.end_task"), sure));
        }
        let picked = popup::ask(self.hwnd, rows, self.above_app(&a.target));
        unsafe {
            match picked {
                0 => {}
                NEW => open(&a.target),
                ADMIN => {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    actions::open_as_admin(a.target);
                }
                END => ending::end(&processes),
                PIN => drop(self.wires.apps.send(if a.pinned { apps::Cmd::Unpin(a.target) } else { apps::Cmd::Pin(a.target) })),
                TAKE_OUT => drop(self.wires.apps.send(apps::Cmd::TakeOut(a.target))),
                NEW_FOLDER => drop(self.wires.apps.send(apps::Cmd::Put(a.target, None))),
                n if (FOLDERS..JUMP).contains(&n) => {
                    if let Some((folder, _)) = folders.into_iter().nth(n - FOLDERS) {
                        let _ = self.wires.apps.send(apps::Cmd::Put(a.target, Some(folder)));
                    }
                }
                // Asked politely so the app can offer to save, not killed.
                CLOSE => a.windows.iter().for_each(|h| {
                    let _ = PostMessageW(Some(HWND(*h as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }),
                n if n >= JUMP => {
                    if let Some(e) = groups.iter_mut().flat_map(|g| g.entries.drain(..)).nth(n - JUMP) {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        e.run(a.exe);
                    }
                }
                n => {
                    if let Some(h) = a.windows.get(n - WINDOWS) {
                        activate(*h);
                    }
                }
            }
            self.set_hover(None, None);
        }
    }
}

/// The "Add to folder" row and its submenu; `new`: `id` of the new folder.
pub(super) fn into_folder(folders: Vec<(usize, String)>, new: usize) -> Row {
    let mut sub: Vec<Row> = folders.iter().map(|(id, name)| Row::new(*id, '\u{E8B7}', name)).collect();
    if !sub.is_empty() {
        sub.push(Row::line());
    }
    sub.push(Row::new(new, '\u{E8F4}', i18n::t("dock.menus.new_folder")));
    Row::more('\u{E8DE}', i18n::t("dock.menus.add_to_folder"), sub)
}
