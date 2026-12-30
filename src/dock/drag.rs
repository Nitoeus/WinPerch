//! Drag and drop: reordering icons on the dock, putting them into folders and pinning.

use super::*;

impl Dock {
    /// Moves a pinned app to the place of the pin under the cursor.
    pub(super) fn drag_to(&mut self, x: f32) {
        let Some((Item::App(from), start)) = self.down else { return };
        if !self.scene.apps.get(from).is_some_and(|a| a.pinned) || (self.scene.drag.is_none() && (x - start).abs() < 8.0) {
            return;
        }
        let pins = self.scene.apps.iter().filter(|a| a.pinned).count();
        let over = self.layout().items.into_iter().find(|(r, i)| matches!(i, Item::App(n) if *n < pins) && x >= r.x && x < r.x + r.w);
        self.scene.drag = Some(from);
        let mut aim = None;
        if let Some((r, Item::App(to))) = over
            && to != from
        {
            let (a, b) = (&self.scene.apps[from], &self.scene.apps[to]);
            let fits = !a.is_folder() && !b.full();
            match drop_on((x - r.x) / r.w, to > from, fits) {
                Over::Edge => {}
                Over::Middle => aim = Some(to),
                Over::Past => {
                    self.moved = true;
                    let a = self.scene.apps.remove(from);
                    self.scene.apps.insert(to, a);
                    self.down = Some((Item::App(to), start));
                    self.scene.drag = Some(to);
                }
            }
        }
        if aim != self.aim {
            (self.aim, self.scene.join) = (aim, None);
            // Becomes a folder only if it waits over it for a bit; not when just passing.
            if aim.is_some() { self.timer(T_JOIN, 300) } else { self.stop_timer(T_JOIN) }
        }
        self.wake();
    }

    /// Shows where something dragged from outside will go; `good`: it can be pinned. No mouse messages arrive during a
    /// drag.
    pub(super) fn pinning(&mut self, at: Option<((i32, i32), bool)>) {
        if at.is_some() {
            self.tuck(false);
            self.open_panel(None);
            self.close_menu(false);
            self.close_preview();
        }
        let l = self.layout();
        let at = at.map(|((x, _), good)| ((x - self.screen.left) as f32 / self.scale, good));
        self.over_desktop(at.map(|(x, _)| bar::on_desktop(&self.scene, &l, x)));
        let insert = at.filter(|(_, good)| *good && !self.to_desktop).map(|(x, _)| bar::insert_at(&self.scene, &l, x));
        self.dirty |= insert != self.scene.insert;
        self.scene.insert = insert;
    }

    /// Is the dragged thing over the desktop button? None: it left the dock. Waiting there shows the desktop, once per
    /// visit to the dock: a shaking hand must not bring the windows back.
    fn over_desktop(&mut self, over: Option<bool>) {
        let before = std::mem::replace(&mut self.to_desktop, over == Some(true));
        self.desktop_shown &= over.is_some();
        match (before, self.to_desktop) {
            (false, true) if !self.desktop_shown => self.timer(T_DESKTOP, 500),
            (true, false) => self.stop_timer(T_DESKTOP),
            _ => {}
        }
    }

    pub(super) fn forget_aim(&mut self) {
        (self.aim, self.scene.join) = (None, None);
        self.stop_timer(T_JOIN);
    }
}

enum Over {
    Edge,
    /// Becomes a folder if dropped.
    Middle,
    /// Passed to the other side: they swap places.
    Past,
}

/// `part`: where the cursor is on the other icon, 0..1 from the left. `right`: dragging to the right.
fn drop_on(part: f32, right: bool, joins: bool) -> Over {
    match if right { part } else { 1.0 - part } {
        _ if !joins => Over::Past,
        p if p > 0.75 => Over::Past,
        p if p > 0.2 => Over::Middle,
        _ => Over::Edge,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No window: what is asked of it is lost, only the state is looked at.
    #[test]
    fn a_dragged_file_waits_on_the_desktop_button_and_is_not_pinned() {
        let (tx, news) = channel();
        let mut d = Dock::with(HWND::default(), None, Outbox { tx, hwnd: 0 }, news, Wires::unheard());
        d.width = 1920.0;
        let (r, _) = *d.layout().items.last().unwrap();
        let (on, off) = (((r.x + r.w / 2.0) as i32, 0), ((r.x - 20.0) as i32, 0));
        d.pinning(Some((off, true)));
        assert!(!d.to_desktop && d.scene.insert.is_some());
        d.pinning(Some((on, true)));
        assert!(d.to_desktop && d.scene.insert.is_none());
        // Shown once: coming back to the button in the same drag does not count again.
        d.desktop_shown = true;
        d.pinning(Some((off, false)));
        assert!(!d.to_desktop && d.desktop_shown && d.scene.insert.is_none());
        d.pinning(None);
        assert!(!d.to_desktop && !d.desktop_shown);
    }
}
