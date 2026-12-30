//! Folder naming: focus and keys while a folder name is typed on the dock.

use super::*;
use crate::clips;
use crate::input::Input;

/// Letters a folder's name may have.
const LONGEST: usize = 24;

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
        let open = self.scene.facts.folder.as_mut().filter(|_| keep && !name.trim().is_empty());
        let Some(f) = open else { return };
        let old = f.target.clone();
        let taken = |n: &str| self.all_apps.iter().any(|a| a.target != old && a.target == apps::folder_key(n));
        let name = apps::free_name(name.trim(), taken);
        // The name also changes here so the panel stays open until the new list arrives.
        for a in std::iter::once(f).chain(&mut self.scene.apps).chain(&mut self.all_apps).filter(|a| a.target == old) {
            (a.target, a.name) = (apps::folder_key(&name), name.clone());
        }
        let _ = self.wires.apps.send(apps::Cmd::Rename(old, name));
    }

    /// Key pressed while typing a name; false if no name is being typed.
    pub(super) fn name_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let Some(name) = &mut self.scene.facts.naming else { return false };
        if key == VK_V && keys::ctrl() {
            let copied = clips::take_line(self.hwnd.0 as isize).unwrap_or_default();
            self.dirty |= name.write(copied.chars(), LONGEST);
        }
        self.dirty |= name.key(key, keys::ctrl());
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
            Some(c) => drop(name.write([c], LONGEST)),
            None => {}
        }
        self.dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_named_like_another_gets_a_number() {
        let (apps, heard) = channel();
        let (tx, news) = channel();
        let mut d = Dock::with(HWND::default(), None, Outbox { tx, hwnd: 0 }, news, Wires { apps, ..Wires::unheard() });
        let make = |n: &str, inside: &str| apps::App { target: apps::folder_key(n), name: n.into(), pinned: true, inside: vec![apps::App { target: inside.into(), name: inside.into(), ..Default::default() }], ..Default::default() };
        d.all_apps = vec![make("Oyunlar", "oyun.exe"), make("Work", "word.exe")];
        d.scene.apps = d.all_apps.clone();
        d.scene.facts.folder = Some(d.scene.apps[1].clone());
        d.scene.sheet = d.scene.module(folder::NAME);
        for (typed, name) in [("Oyunlar", "Oyunlar 2"), (" Oyunlar 2 ", "Oyunlar 2"), ("Work", "Work"), ("  ", "Work")] {
            d.scene.facts.naming = Some(typed.into());
            d.end_naming(true);
            d.refresh_folder();
            let f = d.scene.facts.folder.as_ref().unwrap();
            assert_eq!((f.name.as_str(), f.inside[0].name.as_str(), d.scene.apps[0].name.as_str()), (name, "word.exe", "Oyunlar"), "{typed}");
        }
        let all: Vec<_> = heard.try_iter().filter_map(|c| if let apps::Cmd::Rename(_, n) = c { Some(n) } else { None }).collect();
        assert_eq!(all, ["Oyunlar 2", "Oyunlar 2", "Work"]);
    }
}
