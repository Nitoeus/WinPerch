//! The menu's link with the dock: opening, closing, keyboard, dragging and right click.

use super::{After, Menu, Part, View, power};
use crate::dock::bar::{CANVAS_H, Item};
use crate::dock::menus::into_folder;
use crate::dock::{Dock, T_FRONT, T_PANEL, open, windows_start};
use crate::pins::Pin;
use crate::popup::{self, Row, Spot};
use crate::search::{self, Hit, Kind};
use crate::i18n;
use crate::sys;
use crate::{actions, apps, clips, focus, keys, own};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

impl Dock {
    pub(in crate::dock) fn open_menu(&mut self) {
        self.tuck(false);
        self.open_panel(None);
        self.forget();
        self.close_preview();
        // The bar below, a little room above.
        let room = (self.screen.bottom - self.screen.top) as f32 / self.scale - 84.0;
        self.scene.menu = Some(Menu::new(room, self.width));
        self.come_from(Item::Start);
        self.wake();
        unsafe {
            let front = GetForegroundWindow();
            // On close, focus must not go back to the dock or to Windows' own menu.
            self.came_from = [front, HWND(self.scene.front as _)].into_iter().find(|h| *h != self.hwnd && !windows_start::owns(*h)).unwrap_or_default();
            focus::bring(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
        self.ask();
        search::send(search::Cmd::Warm);
        self.watch_outside();
        self.set_region();
    }

    pub(in crate::dock) fn customise_menu(&mut self) {
        if self.scene.menu.is_none() {
            self.open_menu();
        }
        if let Some(m) = &mut self.scene.menu {
            let before = m.view;
            m.show(View::Options);
            self.menu_changed(before);
        }
    }

    pub(in crate::dock) fn close_menu(&mut self, go_back: bool) {
        let Some(mut menu) = self.scene.menu.take() else { return };
        // A folder closed while its name is being typed or programs are being picked is saved too.
        if let View::Pick(f) = menu.view {
            menu.show(View::Folder(f));
        }
        menu.end_naming();
        menu.cancel_drag();
        focus::cancel(self.hwnd);
        // Hiding postponed while the menu was open is reconsidered.
        self.timer(T_FRONT, 150);
        self.forget();
        self.left.1 = Some(menu);
        self.stop_timer(T_PANEL);
        if self.scene.hover.is_some_and(|h| h.floats()) {
            self.scene.hover = None;
        }
        self.wake();
        self.set_region();
        if go_back && !self.came_from.is_invalid() {
            unsafe {
                let _ = SetForegroundWindow(self.came_from);
            }
        }
    }

    /// Requests the list for what was typed; all programs if nothing was typed.
    fn ask(&mut self) {
        self.queries += 1;
        let Some(m) = &mut self.scene.menu else { return };
        m.asked(self.queries);
        self.dirty = true;
        let out = self.out.clone();
        search::send(if m.searching() { search::Cmd::Query(self.queries, m.text.trim().to_string(), out) } else { search::Cmd::Browse(self.queries, m.wanted(), m.pixels(self.scale), out) });
    }

    pub(in crate::dock) fn press_menu(&mut self, part: Part) {
        if matches!(part, Part::Field | Part::Name) {
            self.click_text(part);
        }
        let Some(m) = &mut self.scene.menu else { return };
        let (before, pixels, entered) = (m.view, m.pixels(self.scale), m.entered());
        let after = m.press(part);
        let sharper = m.pixels(self.scale) != pixels;
        match after {
            After::Stay => {
                self.menu_changed(before);
                if sharper {
                    self.ask();
                }
            }
            After::Power => self.power_menu(),
            After::Copy(text) => {
                // Stays open if the clipboard is busy: the result can be tried again.
                if clips::give_text(self.hwnd.0 as isize, &text) {
                    self.close_menu(true);
                }
            }
            After::Open { target, app } => {
                if entered.unwrap_or_else(actions::admin_held) && actions::elevates(&target) {
                    actions::open_as_admin(target.clone());
                } else {
                    let front = self.came_from;
                    self.launch(target.clone(), front);
                }
                if app {
                    search::send(search::Cmd::Used(target));
                }
                self.close_menu(false);
            }
        }
    }

    /// Lock, sleep, restart and shut down, above their button.
    fn power_menu(&mut self) {
        let l = self.layout();
        let Some((r, _)) = l.items.into_iter().find(|(_, i)| *i == Item::Menu(Part::Power)) else { return };
        let x = self.screen.left + ((r.x + r.w) * self.scale) as i32;
        let y = self.screen.bottom - ((CANVAS_H - r.y + 8.0) * self.scale) as i32;
        let picked = popup::ask(self.hwnd, power::rows(), Spot::AboveEnd(POINT { x, y }));
        self.set_hover(None, None);
        if picked > 0 {
            self.close_menu(false);
            power::now(picked - 1);
        }
    }

    pub(in crate::dock) fn menu_found(&mut self, query: u64, hits: Vec<Hit>, more: bool) {
        let Some(m) = &mut self.scene.menu else { return };
        let go = m.found(query, hits, more);
        self.dirty = true;
        match m.chosen().filter(|_| go) {
            Some(part) => self.press_menu(part),
            None if go => drop(m.entered()),
            None => {}
        }
    }

    fn click_text(&mut self, part: Part) {
        let place = self.layout().items.into_iter().find(|(_, i)| *i == Item::Menu(part)).map(|(r, _)| r);
        let x = self.scene.cursor;
        if let (Some(m), Some(g), Some(r)) = (&mut self.scene.menu, &mut self.gfx, place) {
            m.click_text(g, part, r, x);
            self.dirty = true;
        }
    }

    /// The new page's contents appear as in panels.
    fn menu_changed(&mut self, before: View) {
        if self.scene.menu.as_ref().is_some_and(|m| m.view != before) {
            self.scene.hover = None;
            self.motion.pop.fade.value = 0.0;
        }
        // The menu's height and width may have changed too.
        self.wake();
        self.set_region();
        self.dirty = true;
        // If a search was made before the list arrived, that request was dropped.
        if self.scene.menu.as_ref().is_some_and(|m| m.empty() && !m.searching()) {
            self.ask();
        }
    }

    pub(in crate::dock) fn menu_key(&mut self, key: VIRTUAL_KEY) {
        let Some(m) = &mut self.scene.menu else { return };
        let before = m.view;
        if key == VK_V && keys::ctrl() {
            self.dirty = true;
            if clips::take_line(self.hwnd.0 as isize).is_some_and(|t| m.paste(&t)) {
                self.ask();
            }
            return;
        }
        if let Some(asks) = m.caret_key(key, keys::ctrl()) {
            self.dirty = true;
            if asks {
                self.ask();
            }
            return;
        }
        match key {
            VK_LEFT => m.go(-1, 0),
            VK_RIGHT => m.go(1, 0),
            VK_UP => m.go(0, -1),
            VK_DOWN => m.go(0, 1),
            VK_TAB if !m.searching() => m.show(if m.view == View::All { View::Home } else { View::All }),
            VK_RETURN if m.naming() => m.end_naming(),
            VK_RETURN => {
                if let Some(p) = m.enter(actions::admin_held()) {
                    self.press_menu(p);
                }
                return;
            }
            VK_ESCAPE if !m.back() => return self.close_menu(true),
            VK_ESCAPE => {}
            _ => return,
        }
        self.menu_changed(before);
    }

    pub(in crate::dock) fn menu_char(&mut self, unit: u32) {
        let Some(m) = &mut self.scene.menu else { return };
        let before = m.view;
        let asks = match char::from_u32(unit) {
            Some('\u{8}') if m.text.is_empty() && !m.naming() => {
                m.back();
                return self.menu_changed(before);
            }
            Some('\u{8}') => m.write(None),
            Some(c) if !c.is_control() => m.write(Some(c)),
            _ => return,
        };
        self.dirty = true;
        if asks {
            self.ask();
        }
    }

    /// Dragging starts once a held pin moves 6 units.
    pub(in crate::dock) fn drag_menu(&mut self, x: f32, y: f32) {
        let Some((Item::Menu(part), from)) = self.down else { return };
        let place = self.layout().menu;
        let (Some(m), Some(p)) = (&mut self.scene.menu, place) else { return };
        let far = (x - from).abs().max((y - self.down_y).abs()) > 6.0;
        if m.can_drag(part) && (m.dragging() || far) {
            m.drag_to(part, x, y, p);
            self.dirty = true;
        }
    }

    /// Right click somewhere in the menu.
    pub(in crate::dock) fn right_menu(&mut self, part: Part) {
        const OPEN: usize = 1;
        const ADMIN: usize = 2;
        const PIN: usize = 3;
        const DOCK: usize = 4;
        const OUT: usize = 5;
        const REMOVE: usize = 6;
        const REVEAL: usize = 7;
        const RENAME: usize = 8;
        const UNGROUP: usize = 9;
        const NEW: usize = 10;
        const COPY: usize = 11;
        const INTO: usize = 100;
        let Some(m) = &self.scene.menu else { return };
        let before = m.view;
        let hit = m.hit(part).cloned();
        let folder = match part {
            Part::Pin(i) if matches!(m.pins.0.get(i), Some(Pin::Folder { .. })) => Some(i),
            _ => None,
        };
        let mut list: Vec<Row> = Vec::new();
        let on_dock = hit.as_ref().is_some_and(|h| apps::pinned(&h.target) == Some(true));
        match (&hit, folder) {
            (_, Some(_)) => list.extend([Row::new(OPEN, '\u{E838}', i18n::t("dock.start.host.open")), Row::new(RENAME, '\u{E8AC}', i18n::t("dock.start.host.rename")), Row::line(), Row::new(UNGROUP, '\u{ECC9}', i18n::t("dock.start.host.ungroup"))]),
            (Some(h), _) if h.kind == Kind::App => {
                list.push(Row::new(OPEN, '\u{E8E5}', i18n::t("dock.start.host.open")));
                let ours = own::Own::of_target(&h.target).is_some();
                list.extend(of_file(h, ADMIN, REVEAL));
                list.push(Row::line());
                list.push(if m.pins.has(&h.target) { Row::new(PIN, '\u{E77A}', i18n::t("dock.start.host.unpin_from_start")) } else { Row::new(PIN, '\u{E718}', i18n::t("dock.start.host.pin_to_start")) });
                let folders = m.pins.0.iter().enumerate().filter_map(|(i, p)| if let Pin::Folder { name, apps } = p { (!apps.contains(&h.target)).then(|| (INTO + i, name.clone())) } else { None }).collect();
                list.push(into_folder(folders, NEW));
                if let Part::Inside(_) = part {
                    list.push(Row::new(OUT, '\u{E74A}', i18n::t("dock.start.host.take_out_of_folder")));
                }
                list.push(Row::new(DOCK, '\u{E90E}', if on_dock { i18n::t("dock.start.host.unpin_from_dock") } else { i18n::t("dock.start.host.pin_to_dock") }));
                // Our own programs come and go with WinPerch.
                if !ours {
                    list.push(Row::line());
                    list.push(Row::new(REMOVE, '\u{E74D}', i18n::t("dock.start.host.uninstall")));
                }
            }
            (Some(h), _) if h.kind == Kind::File => list.extend([Row::new(OPEN, '\u{E8E5}', i18n::t("dock.start.host.open")), Row::new(REVEAL, '\u{E838}', i18n::t("dock.start.host.show_in_folder")), Row::new(COPY, '\u{E8C8}', i18n::t("shell.actions.copy_path"))]),
            (Some(h), _) if h.kind == Kind::Command => {
                list.push(Row::new(OPEN, '\u{E8E5}', i18n::t("dock.start.host.open")));
                list.extend(of_file(h, ADMIN, REVEAL));
            }
            (Some(h), _) if h.kind == Kind::Answer => list.push(Row::new(OPEN, '\u{E8C8}', i18n::t("dock.start.host.copy"))),
            (Some(_), _) => list.push(Row::new(OPEN, '\u{E8E5}', i18n::t("dock.start.host.open"))),
            _ => return,
        }
        let picked = popup::ask(self.hwnd, list, Spot::cursor());
        if picked == 0 {
            return;
        }
        if picked == OPEN {
            return self.press_menu(part);
        }
        let Some(m) = &mut self.scene.menu else { return };
        if let Some(f) = folder {
            if picked == RENAME {
                m.show(View::Folder(f));
                m.start_naming();
            } else {
                m.edit(|p| p.ungroup(f));
            }
            return self.menu_changed(before);
        }
        let Some(target) = hit.map(|h| h.target) else { return };
        match picked {
            ADMIN | REVEAL | REMOVE => {
                match picked {
                    ADMIN => actions::open_as_admin(target),
                    REVEAL => sys::open(actions::file_of(&target).unwrap_or(target), true),
                    _ => open("ms-settings:appsfeatures"),
                }
                return self.close_menu(false);
            }
            // Stays open if the clipboard is busy: it can be tried again.
            COPY => {
                if clips::give_text(self.hwnd.0 as isize, &target) {
                    self.close_menu(true);
                }
                return;
            }
            PIN if m.pins.has(&target) => m.unpin(&target),
            PIN => m.edit(|p| p.add(&target)),
            OUT => {
                if let (Part::Inside(i), View::Folder(f)) = (part, m.view) {
                    m.edit(|p| p.take_out(f, i));
                }
            }
            DOCK => {
                let cmd = if on_dock { apps::Cmd::Unpin(target) } else { apps::Cmd::Pin(target) };
                let _ = self.wires.apps.send(cmd);
            }
            NEW => {
                let f = m.make_folder();
                m.put_into(f, &target);
                // It was made at the end.
                m.show(View::Folder(m.pins.0.len() - 1));
                m.start_naming();
            }
            id => {
                m.put_into(id - INTO, &target);
                if let View::Folder(_) = m.view {
                    m.show(View::Home);
                }
            }
        }
        self.menu_changed(before);
    }
}

/// Rows for the program behind it, if there is one: run as administrator, show it in its folder.
fn of_file(h: &Hit, admin: usize, reveal: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    if actions::elevates(&h.target) {
        rows.push(Row::new(admin, '\u{E7EF}', i18n::t("dock.start.host.run_as_administrator")).note("Ctrl+Shift+Enter"));
    }
    if actions::file_of(&h.target).is_some() {
        rows.push(Row::new(reveal, '\u{E838}', i18n::t("shell.actions.open_file_location")));
    }
    rows
}
