//! Dragging pins: to another place, into a folder and out of it.

use super::*;
use stack::What;

/// Where the dragged one will be dropped.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Aim {
    Nothing,
    Before(usize),
    Into(usize),
    /// Out of the folder.
    Out,
}

pub(super) struct Drag {
    pub part: Part,
    pub x: f32,
    pub y: f32,
    pub aim: Aim,
}

impl Menu {
    pub fn can_drag(&self, part: Part) -> bool {
        matches!(part, Part::Pin(_) | Part::Inside(_)) && !self.searching()
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// `p`: position of the menu.
    pub fn drag_to(&mut self, part: Part, x: f32, y: f32, p: Rect) {
        // The list scrolls when nearing the edge.
        let body = self.body(p);
        if y < body.y + 14.0 {
            self.scroll(-10.0);
        } else if y > body.y + body.h - 14.0 {
            self.scroll(10.0);
        }
        let out = matches!(part, Part::Inside(_)) && self.head(p).iter().any(|(r, q)| *q == Part::Back && r.has(x, y));
        let aim = if out { Aim::Out } else { self.aim(part, x - body.x, y - body.y + self.top) };
        self.drag = Some(Drag { part, x, y, aim });
    }

    /// `x`, `y`: in the scrolling area.
    pub(super) fn aim(&self, part: Part, x: f32, y: f32) -> Aim {
        let folder = matches!(part, Part::Pin(i) if matches!(self.pins.0.get(i), Some(Pin::Folder { .. })));
        let mut end = 0.0;
        for b in self.blocks().0 {
            if matches!(b.what, What::Part(Part::Pin(_) | Part::Inside(_))) {
                end = b.r.y + b.r.h;
            }
            if !b.r.has(x, y) {
                continue;
            }
            let side = (x - b.r.x) / b.r.w;
            return match (part, b.what) {
                (Part::Pin(from), What::Part(Part::Pin(to))) if from == to => Aim::Nothing,
                (Part::Pin(_), What::Part(Part::Pin(to))) if !folder && (0.25..0.75).contains(&side) => Aim::Into(to),
                (Part::Pin(_), What::Part(Part::Pin(to))) | (Part::Inside(_), What::Part(Part::Inside(to))) => Aim::Before(to + (side >= 0.5) as usize),
                _ => Aim::Nothing,
            };
        }
        // Empty room of the last row: moves to the end.
        if y < end && y > end - self.look.cell_h() { Aim::Before(usize::MAX) } else { Aim::Nothing }
    }

    pub fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub fn drop_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        match (d.part, d.aim, self.view) {
            (Part::Pin(from), Aim::Into(to), _) => self.edit(|p| p.join(from, to)),
            (Part::Pin(from), Aim::Before(to), _) => self.edit(|p| p.shift(from, to)),
            (Part::Inside(from), Aim::Before(to), View::Folder(f)) => self.edit(|p| p.shift_inside(f, from, to)),
            (Part::Inside(from), Aim::Out, View::Folder(f)) => self.edit(|p| p.take_out(f, from)),
            _ => {}
        }
    }
}
