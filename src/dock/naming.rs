//! Folder naming: focus and keys while a folder name is typed on the dock.

use super::*;
use crate::input::Input;

impl Dock {
    /// Typing a folder name needs focus; the dock takes it only for this.
    /// If it is being typed already, the click moves the caret.
    pub(super) fn start_naming(&mut self) {
        self.dirty = true;
        let title = self.layout().items.into_iter().find(|(_, i)| *i == Item::Panel(folder::TITLE)).map(|(r, _)| folder::title_line(r));
        if let (Some(name), Some(g), Some(line)) = (&mut self.scene.facts.naming, &mut self.gfx, title) {
            return name.click(g, folder::STRONG, self.scene.cursor - line.x);
        }
        if self.scene.facts.naming.replace(Input::default()).is_none() {
            unsafe {
                let front = GetForegroundWindow();
                // The context menu may already have taken focus.
                self.came_from = if front == self.hwnd { HWND(self.scene.front as _) } else { front };
                focus::bring(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
    }

    /// A name left empty stays as before.
    pub(super) fn end_naming(&mut self, keep: bool) {
        let Some(name) = self.scene.facts.naming.take() else { return };
        focus::cancel(self.hwnd);
        self.dirty = true;
        let name = name.trim().to_string();
        if let Some(f) = self.scene.facts.folder.as_mut().filter(|_| keep && !name.is_empty()) {
            let (old, new) = (f.target.clone(), apps::folder_key(&name));
            // The name also changes here so the panel stays open until the new list arrives.
            for a in std::iter::once(f).chain(&mut self.scene.apps).chain(&mut self.all_apps).filter(|a| a.target == old) {
                (a.target, a.name) = (new.clone(), name.clone());
            }
            let _ = self.wires.apps.send(apps::Cmd::Rename(old, name));
        }
    }

    /// Key pressed while typing a name; false if no name is being typed.
    pub(super) fn name_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let Some(name) = &mut self.scene.facts.naming else { return false };
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        self.dirty |= name.key(key, ctrl);
        if matches!(key, VK_RETURN | VK_ESCAPE) {
            self.end_naming(key == VK_RETURN);
            unsafe {
                let _ = SetForegroundWindow(self.came_from);
            }
        }
        true
    }

    pub(super) fn name_char(&mut self, unit: u32) -> bool {
        let Some(name) = &mut self.scene.facts.naming else { return false };
        match char::from_u32(unit) {
            Some('\u{8}') => drop(name.erase()),
            Some(c) => drop(name.write([c], 24)),
            None => {}
        }
        self.dirty = true;
        true
    }
}
