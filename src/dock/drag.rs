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

    /// Shows where something dragged from outside will go. No mouse messages arrive during a drag.
    pub(super) fn pinning(&mut self, at: Option<(i32, i32)>) {
        if at.is_some() {
            self.tuck(false);
            self.open_panel(None);
            self.close_menu(false);
            self.close_preview();
        }
        let insert = at.map(|(x, _)| bar::insert_at(&self.scene, &self.layout(), (x - self.screen.left) as f32 / self.scale));
        self.dirty |= insert != self.scene.insert;
        self.scene.insert = insert;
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
