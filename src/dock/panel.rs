//! Panel: opening, serving and sliding the panel opened by dock buttons.

use super::*;

impl Dock {
    /// Opens the panel, switches to another or closes it.
    pub(super) fn open_panel(&mut self, sheet: Option<usize>) {
        if sheet == self.scene.sheet {
            return;
        }
        self.end_naming(true);
        self.forget();
        self.left.0 = std::mem::replace(&mut self.scene.sheet, sheet);
        self.serve(sheet);
        if let Some(i) = sheet {
            // The previous one's contents give way to the new one at once.
            self.forget();
            self.scene.modules[i].opened();
            self.come_from(self.scene.button(i));
            self.close_menu(false);
            self.close_preview();
            // The dock does not take focus; only this timer catches clicks outside while a panel is open.
            self.timer(T_PANEL, 60);
        } else {
            self.stop_timer(T_PANEL);
        }
        if self.scene.hover.is_some_and(|h| h.floats()) {
            self.scene.hover = None;
        }
        self.wake();
        self.set_region();
    }

    /// The closing panel and menu faded.
    pub(super) fn forget(&mut self) {
        if let (Some(i), _) = std::mem::take(&mut self.left) {
            self.scene.modules[i].closed();
        }
    }

    /// The panel or menu comes out of this button; its contents appear from scratch.
    pub(super) fn come_from(&mut self, button: Item) {
        self.motion.pop.home = self.layout().middle(button);
        self.motion.pop.fade.value = 0.0;
    }

    /// Runs the panel's services and stops the others. Services are shared by all docks: one closing here
    /// must not stop a panel just opened on another screen.
    pub(super) fn serve(&self, sheet: Option<usize>) {
        static OWNER: AtomicIsize = AtomicIsize::new(0);
        let me = self.hwnd.0 as isize;
        if sheet.is_some() {
            OWNER.store(me, Ordering::SeqCst);
        } else if OWNER.compare_exchange(me, 0, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return;
        }
        for (i, m) in self.scene.modules.iter().enumerate() {
            m.serve(sheet == Some(i));
        }
    }

    pub(super) fn press_panel(&mut self, hit: Hit, right: bool) {
        let Some(i) = self.scene.sheet else { return };
        let before = self.shape();
        let after = self.scene.modules[i].press(hit, right, &self.scene.facts);
        self.changed(before);
        match after {
            After::Stay => {}
            After::Close => self.open_panel(None),
            After::Open(target) => {
                self.open_panel(None);
                open(&target);
            }
            After::App(target) => {
                let app = self.app(&target).cloned();
                self.open_panel(None);
                if let Some(a) = app {
                    self.press_app(a);
                }
            }
            After::Menu(target) => {
                if let Some(a) = self.app(&target).cloned() {
                    self.menu(a, true);
                }
            }
            After::Rename => self.start_naming(),
            After::Show(id) => {
                let running = self.scene.apps.iter().flat_map(|a| a.each()).find(|a| a.ids.iter().any(|x| x.eq_ignore_ascii_case(&id))).and_then(|a| a.windows.first().copied());
                self.open_panel(None);
                match running {
                    Some(h) => activate(h),
                    None => open(&format!("shell:AppsFolder\\{id}")),
                }
            }
        }
    }

    /// Slider being held: its module and part.
    pub(super) fn sliding(&self) -> Option<(usize, Hit)> {
        match (self.scene.sheet, self.down) {
            (Some(i), Some((Item::Panel(hit), _))) if self.scene.modules[i].slides(hit) => Some((i, hit)),
            _ => None,
        }
    }

    pub(super) fn slide(&mut self, x: f32) {
        let Some((i, hit)) = self.sliding() else { return };
        let Some(v) = self.layout().items.iter().find(|(_, i)| *i == Item::Panel(hit)).map(|(r, _)| theme::part(*r, x)) else { return };
        self.scene.modules[i].slide(hit, v, &mut self.scene.facts);
        self.dirty = true;
    }

    pub(super) fn check_panel(&mut self) {
        unsafe {
            let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            if held(VK_ESCAPE) || ((held(VK_LBUTTON) || held(VK_RBUTTON)) && WindowFromPoint(p) != self.hwnd) {
                self.open_panel(None);
                self.close_menu(false);
            }
        }
    }
}
