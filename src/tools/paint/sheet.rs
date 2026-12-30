//! The picture being drawn: finished pixels, what is being tried on top of them, undo and redo.

use crate::image;
use crate::marks::Canvas;

/// Undo keeps at most this many bytes; the last step is always kept.
const MOST_KEPT: usize = 400 << 20;

/// Part of the picture in pixels; right and bottom are not included.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Area {
    /// Pixels between two corners and `more` around them, inside a picture of this size. None if nothing is left.
    pub fn around(a: (f32, f32), b: (f32, f32), more: f32, (w, h): (u32, u32)) -> Option<Self> {
        let low = |a: f32, b: f32, most: u32| (a.min(b) - more).floor().clamp(0.0, most as f32) as u32;
        let high = |a: f32, b: f32, most: u32| (a.max(b) + more).ceil().clamp(0.0, most as f32) as u32;
        let r = Self { left: low(a.0, b.0, w), top: low(a.1, b.1, h), right: high(a.0, b.0, w), bottom: high(a.1, b.1, h) };
        (r.left < r.right && r.top < r.bottom).then_some(r)
    }

    pub fn join(self, b: Self) -> Self {
        Self { left: self.left.min(b.left), top: self.top.min(b.top), right: self.right.max(b.right), bottom: self.bottom.max(b.bottom) }
    }

    pub fn size(self) -> (u32, u32) {
        (self.right - self.left, self.bottom - self.top)
    }

    /// Where each of its rows lies in the bytes of a picture `w` wide.
    fn rows(self, w: u32) -> impl Iterator<Item = std::ops::Range<usize>> {
        (self.top..self.bottom).map(move |y| {
            let start = (y as usize * w as usize + self.left as usize) * 4;
            start..start + (self.right - self.left) as usize * 4
        })
    }
}

/// What a change replaced.
enum Step {
    Part(Area, Vec<u8>),
    Whole(u32, u32, Vec<u8>),
}

impl Step {
    fn bytes(&self) -> usize {
        let (Step::Part(_, px) | Step::Whole(_, _, px)) = self;
        px.len()
    }
}

pub struct Sheet {
    pub w: u32,
    pub h: u32,
    /// Finished pixels: opaque; blue, green, red and 255.
    pub px: Vec<u8>,
    /// Same with the unfinished drawing on it: what is on the screen.
    pub shown: Vec<u8>,
    draft: Option<Area>,
    /// What the graphics card has not got yet.
    changed: Option<Area>,
    past: Vec<Step>,
    future: Vec<Step>,
    /// It began as empty paper, not as a picture.
    blank: bool,
    /// Room was made for something still being placed: what could be done again before, and whether it was edited.
    grown: Option<(Vec<Step>, bool)>,
    /// Key of the picture on the graphics card; new when the size changes.
    pub id: u64,
    stale: Option<u64>,
    /// Changed since it was saved.
    pub edited: bool,
}

impl Sheet {
    pub fn new(w: u32, h: u32, px: Vec<u8>) -> Self {
        Self { w, h, shown: px.clone(), px, draft: None, changed: None, past: Vec::new(), future: Vec::new(), blank: false, grown: None, id: image::new_id(), stale: None, edited: false }
    }

    pub fn blank(w: u32, h: u32) -> Self {
        Self { blank: true, ..Self::new(w, h, vec![255; w as usize * h as usize * 4]) }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    pub fn whole(&self) -> Area {
        Area { left: 0, top: 0, right: self.w, bottom: self.h }
    }

    /// Empty paper on which nothing has been drawn yet.
    pub fn untouched(&self) -> bool {
        self.blank && self.past.is_empty() && !self.edited
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    fn mark(&mut self, a: Area) {
        self.changed = Some(self.changed.map_or(a, |c| c.join(a)));
    }

    /// Replaces the unfinished drawing: `draw` paints within `area` only.
    pub fn try_on(&mut self, area: Option<Area>, draw: impl FnOnce(&mut Canvas)) {
        self.drop_draft();
        if let Some(a) = area {
            draw(&mut Canvas { w: self.w, h: self.h, px: &mut self.shown });
            self.draft = Some(a);
            self.mark(a);
        }
    }

    /// Adds to the unfinished drawing. `draw` gets the finished pixels and the ones shown.
    pub fn add(&mut self, area: Area, draw: impl FnOnce(&[u8], &mut [u8])) {
        draw(&self.px, &mut self.shown);
        self.draft = Some(self.draft.map_or(area, |d| d.join(area)));
        self.mark(area);
    }

    pub fn drop_draft(&mut self) {
        if let Some(a) = self.draft.take() {
            for r in a.rows(self.w) {
                self.shown[r.clone()].copy_from_slice(&self.px[r]);
            }
            self.mark(a);
        }
    }

    /// The unfinished drawing becomes part of the picture.
    pub fn finish(&mut self) {
        self.grown = None;
        let Some(a) = self.draft.take() else { return };
        let old = self.cut(a);
        for r in a.rows(self.w) {
            self.px[r.clone()].copy_from_slice(&self.shown[r]);
        }
        self.remember(Step::Part(a, old));
    }

    /// Puts another picture in place of this one; can be undone.
    pub fn replace(&mut self, w: u32, h: u32, px: Vec<u8>) {
        self.drop_draft();
        let old = self.exchange(Step::Whole(w, h, px));
        self.remember(old);
    }

    pub fn crop(&mut self, a: Area) {
        let (w, h) = a.size();
        self.drop_draft();
        self.replace(w, h, self.cut(a));
    }

    /// Drops the unfinished drawing, and the room made for it.
    pub fn give_up(&mut self) {
        self.drop_draft();
        if let Some((future, edited)) = self.grown.take() {
            self.undo();
            (self.future, self.edited) = (future, edited);
        }
    }

    /// Makes room at the right and bottom, in white, for something about to be placed.
    pub fn grow(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(self.w), h.max(self.h));
        if (w, h) == self.size() {
            return;
        }
        self.drop_draft();
        let mut px = vec![255; w as usize * h as usize * 4];
        for (y, r) in self.whole().rows(self.w).enumerate() {
            let start = y * w as usize * 4;
            px[start..start + r.len()].copy_from_slice(&self.px[r]);
        }
        let before = (std::mem::take(&mut self.future), self.edited);
        self.replace(w, h, px);
        self.grown = Some(before);
    }

    fn cut(&self, a: Area) -> Vec<u8> {
        a.rows(self.w).flat_map(|r| &self.px[r]).copied().collect()
    }

    fn remember(&mut self, s: Step) {
        self.past.push(s);
        self.future.clear();
        self.edited = true;
        let mut kept: usize = self.past.iter().map(Step::bytes).sum();
        while kept > MOST_KEPT && self.past.len() > 1 {
            kept -= self.past.remove(0).bytes();
        }
    }

    /// Puts the step's pixels in place and returns what was there.
    fn exchange(&mut self, s: Step) -> Step {
        match s {
            Step::Part(a, px) => {
                let old = self.cut(a);
                for (r, new) in a.rows(self.w).zip(px.chunks_exact(a.size().0 as usize * 4)) {
                    self.px[r.clone()].copy_from_slice(new);
                    self.shown[r].copy_from_slice(new);
                }
                self.mark(a);
                Step::Part(a, old)
            }
            Step::Whole(w, h, px) => {
                let old = Step::Whole(self.w, self.h, std::mem::replace(&mut self.px, px));
                (self.w, self.h) = (w, h);
                self.shown = self.px.clone();
                self.stale = self.stale.or(Some(self.id));
                (self.id, self.changed) = (image::new_id(), None);
                old
            }
        }
    }

    pub fn undo(&mut self) {
        self.drop_draft();
        if let Some(s) = self.past.pop() {
            let s = self.exchange(s);
            self.future.push(s);
            self.edited = true;
        }
    }

    pub fn redo(&mut self) {
        self.drop_draft();
        if let Some(s) = self.future.pop() {
            let s = self.exchange(s);
            self.past.push(s);
            self.edited = true;
        }
    }

    /// For the graphics card: the picture to forget and the part to send again.
    pub fn take_changes(&mut self) -> (Option<u64>, Option<[u32; 4]>) {
        (self.stale.take(), self.changed.take().map(|a| [a.left, a.top, a.right, a.bottom]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(s: &mut Sheet, x: u32, y: u32, v: u8) {
        let a = Area { left: x, top: y, right: x + 1, bottom: y + 1 };
        s.try_on(Some(a), |c| c.px[((y * c.w + x) * 4) as usize] = v);
    }

    #[test]
    fn steps_go_back_and_forth() {
        let mut s = Sheet::blank(8, 6);
        assert!(s.untouched());
        let clean = s.px.clone();
        dot(&mut s, 2, 3, 10);
        // Only being tried: the picture itself has not changed, and the next try starts clean.
        assert!(s.px == clean && s.shown != clean);
        dot(&mut s, 7, 5, 20);
        s.finish();
        let one = s.px.clone();
        assert_eq!((one.iter().filter(|v| **v != 255).count(), one == s.shown), (1, true));
        s.crop(Area { left: 4, top: 4, right: 8, bottom: 6 });
        assert_eq!((s.size(), s.px[(4 + 3) * 4]), ((4, 2), 20));
        s.grow(5, 9);
        assert_eq!((s.size(), s.px[(5 + 3) * 4], s.px.len()), ((5, 9), 20, 5 * 9 * 4));
        (0..3).for_each(|_| s.undo());
        assert!(s.px == clean && s.shown == clean && s.size() == (8, 6) && !s.can_undo());
        s.undo();
        s.redo();
        assert!(s.px == one && s.can_redo());
        // Something new: there is no way forward any more.
        dot(&mut s, 0, 0, 1);
        s.finish();
        assert!(!s.can_redo() && s.edited);
    }

    #[test]
    fn room_made_for_nothing_is_taken_back() {
        let mut s = Sheet::blank(8, 6);
        dot(&mut s, 2, 3, 10);
        s.finish();
        s.undo();
        s.edited = false;
        let clean = s.px.clone();
        s.grow(20, 3);
        dot(&mut s, 19, 1, 10);
        assert!(s.size() == (20, 6) && s.edited);
        s.give_up();
        // As if nothing had happened: what was undone before can still be done again.
        assert!(s.size() == (8, 6) && s.px == clean && s.shown == clean && !s.edited && s.can_redo() && !s.can_undo());
        // Once it is put down the room stays, and giving up something else later does not take it back.
        s.grow(20, 3);
        dot(&mut s, 19, 1, 10);
        s.finish();
        dot(&mut s, 0, 0, 10);
        s.give_up();
        assert_eq!((s.size(), s.px[(20 + 19) * 4], s.px[0]), ((20, 6), 10, 255));
        // A picture opened from a file is not empty paper.
        assert!(!Sheet::new(8, 6, clean).untouched());
    }

    #[test]
    fn only_what_changed_is_sent_again() {
        let mut s = Sheet::blank(100, 100);
        dot(&mut s, 5, 6, 0);
        assert_eq!(s.take_changes(), (None, Some([5, 6, 6, 7])));
        s.drop_draft();
        assert_eq!(s.take_changes(), (None, Some([5, 6, 6, 7])));
        let id = s.id;
        s.grow(200, 100);
        assert!(s.id != id && s.take_changes() == (Some(id), None));
    }

    #[test]
    fn an_area_stays_inside_the_picture() {
        assert_eq!(Area::around((9.0, -5.0), (3.0, 4.0), 1.5, (10, 10)), Some(Area { left: 1, top: 0, right: 10, bottom: 6 }));
        assert_eq!(Area::around((20.0, 20.0), (30.0, 30.0), 2.0, (10, 10)), None);
    }
}
