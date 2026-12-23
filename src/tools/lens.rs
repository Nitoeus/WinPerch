//! How a picture is seen in a window: how large, and which part of it. Shared by paint and pictures.

use crate::gfx::Rect;

const ZOOMS: [f32; 15] = [0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 16.0];

#[derive(Clone, Copy, Debug)]
pub struct Lens {
    /// Screen pixels per pixel of the picture.
    pub zoom: f32,
    /// Place in the picture that stands in the middle of `room`.
    pub middle: (f32, f32),
    /// Screen pixels per dip.
    pub scale: f32,
    /// Where the picture is seen, in dips.
    pub room: Rect,
    /// Size of the picture.
    pub side: (u32, u32),
}

impl Lens {
    fn k(&self) -> f32 {
        self.zoom / self.scale
    }

    /// The picture's place in the window, on whole screen pixels.
    pub fn place(&self) -> Rect {
        let (t, k, s) = (self.room, self.k(), self.scale);
        let whole = |v: f32| (v * s).round() / s;
        Rect::new(whole(t.x + t.w / 2.0 - self.middle.0 * k), whole(t.y + t.h / 2.0 - self.middle.1 * k), self.side.0 as f32 * k, self.side.1 as f32 * k)
    }

    pub fn on_picture(&self, at: (f32, f32)) -> (f32, f32) {
        let (r, k) = (self.place(), self.k());
        ((at.0 - r.x) / k, (at.1 - r.y) / k)
    }

    pub fn in_window(&self, p: (f32, f32)) -> (f32, f32) {
        let (r, k) = (self.place(), self.k());
        (r.x + p.0 * k, r.y + p.1 * k)
    }

    /// The picture cannot be pushed out of sight; a small one stays in the middle.
    pub fn settle(&mut self) {
        let k = self.k();
        let one = |middle: f32, room: f32, side: u32| {
            let (half, side) = (room / 2.0 / k, side as f32);
            // A little of the table shows around the edges.
            let edge = 24.0 / k;
            if side <= 2.0 * half { side / 2.0 } else { middle.clamp(half - edge, side - half + edge) }
        };
        self.middle = (one(self.middle.0, self.room.w, self.side.0), one(self.middle.1, self.room.h, self.side.1));
    }

    /// The zoom at which the whole picture is in view; never enlarged.
    pub fn whole(&self) -> f32 {
        let room = ((self.room.w - 24.0) * self.scale, (self.room.h - 24.0) * self.scale);
        (room.0 / self.side.0 as f32).min(room.1 / self.side.1 as f32).min(1.0)
    }

    pub fn fits(&self) -> bool {
        (self.zoom - self.whole()).abs() < 0.001
    }

    /// Whole picture in view. `turn`: if it already is, its real size instead.
    pub fn fit(&mut self, turn: bool) {
        self.zoom = if turn && self.fits() { 1.0 } else { self.whole() };
        self.middle = (self.side.0 as f32 / 2.0, self.side.1 as f32 / 2.0);
        self.settle();
    }

    /// Next step in or out; the place at `at` stays under it.
    pub fn step(&mut self, larger: bool, at: (f32, f32)) {
        let next = if larger { ZOOMS.into_iter().find(|z| *z > self.zoom + 0.001) } else { ZOOMS.into_iter().rev().find(|z| *z < self.zoom - 0.001) };
        let Some(zoom) = next else { return };
        let (p, t) = (self.on_picture(at), self.room);
        self.zoom = zoom;
        let k = self.k();
        self.middle = (p.0 - (at.0 - t.x - t.w / 2.0) / k, p.1 - (at.1 - t.y - t.h / 2.0) / k);
        self.settle();
    }

    /// The picture was held at `from` when `middle` stood in the middle, and is now at `at`.
    pub fn pull(&mut self, from: (f32, f32), middle: (f32, f32), at: (f32, f32)) {
        let k = self.k();
        self.middle = (middle.0 - (at.0 - from.0) / k, middle.1 - (at.1 - from.1) / k);
        self.settle();
    }
}
