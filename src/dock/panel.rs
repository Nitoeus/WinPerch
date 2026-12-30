//! Panel: opening, serving and sliding the panel opened by dock buttons.

use super::*;

/// Esc pressed while another program has the keyboard.
#[derive(Default)]
pub(super) struct Esc {
    /// This press came here as a key: it has been answered.
    pub heard: bool,
}

impl Esc {
    /// Is this a press that nobody here has heard of? `state`: of the key, as `GetAsyncKeyState` tells it. `ours`: the
    /// dock has the keyboard, the press comes as a key.
    fn pressed(&mut self, state: i16, ours: bool) -> bool {
        let new = state != 0 && !ours && !self.heard;
        self.heard &= state < 0;
        new
    }
}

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
            self.watch_outside();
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
        let Some(v) = self.layout().items.iter().find(|(_, i)| *i == Item::Panel(hit)).map(|(r, _)| theme::part(tile::held(*r), x)) else { return };
        self.scene.modules[i].slide(hit, v, &mut self.scene.facts);
        self.dirty = true;
    }

    /// The dock does not take focus; only this timer catches clicks and Esc elsewhere while something is open.
    pub(super) fn watch_outside(&mut self) {
        // What was pressed before does not count.
        popup::clicks();
        self.esc.heard = unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0;
        self.timer(T_PANEL, 60);
    }

    pub(super) fn check_panel(&mut self) {
        unsafe {
            let esc = self.esc.pressed(GetAsyncKeyState(VK_ESCAPE.0 as i32), GetForegroundWindow() == self.hwnd);
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // A slider that is held may be dragged out of the panel.
            let clicked = popup::clicks() && GetCapture() != self.hwnd && WindowFromPoint(p) != self.hwnd;
            if esc || clicked {
                self.open_panel(None);
                self.close_menu(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_press_of_esc_closes_one_thing() {
        const DOWN: i16 = i16::MIN;
        let mut e = Esc::default();
        // Pressed elsewhere: held, or let go again before anyone looked.
        assert!(!e.pressed(0, false) && e.pressed(DOWN, false) && e.pressed(1, false));
        // With the keyboard here it comes as a key, which may not have been read yet.
        assert!(!e.pressed(DOWN, true));
        // The key gave the keyboard away: the finger is still on it.
        e.heard = true;
        assert!(!e.pressed(DOWN | 1, false) && !e.pressed(DOWN, false) && !e.pressed(0, false));
        assert!(e.pressed(DOWN, false));
        // A quick tap, over before the look.
        e.heard = true;
        assert!(!e.pressed(1, false) && e.pressed(1, false));
    }

    /// Counts the rows it is asked to move.
    struct Counts(std::rc::Rc<std::cell::Cell<i64>>);

    impl modules::Module for Counts {
        fn name(&self) -> &'static str {
            "counts"
        }
        fn button(&self, _: &mut Gfx, _: &theme::Theme, _: Rect, _: &Facts, _: bool) {}
        fn label(&self, _: &Facts, _: f32) -> String {
            String::new()
        }
        fn scroll(&mut self, by: i64, _: Option<Hit>, _: &Facts) -> bool {
            self.0.set(self.0.get() + by);
            true
        }
    }

    #[test]
    fn small_turns_of_the_wheel_add_up_to_a_row() {
        let ((audio, heard), (tx, news)) = (channel(), channel());
        let mut d = Dock::with(HWND::default(), None, Outbox { tx, hwnd: 0 }, news, Wires { audio, ..Wires::unheard() });
        let rows = std::rc::Rc::new(std::cell::Cell::new(0));
        d.scene.modules = vec![Box::new(Counts(rows.clone()))];
        d.scene.sheet = Some(0);
        let mut turn = |by: i16| {
            d.on_message(WM_MOUSEWHEEL, WPARAM((by as u16 as usize) << 16), LPARAM(0));
            rows.get()
        };
        assert_eq!((0..11).map(|_| turn(10)).last(), Some(0));
        assert_eq!((turn(10), turn(-240)), (-1, 1));
        // Not even the smallest turn over a panel changes the volume.
        assert!(heard.try_recv().is_err());
    }
}
