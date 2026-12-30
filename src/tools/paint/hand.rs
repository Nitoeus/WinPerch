//! What the mouse does on the picture with each tool, and placing text, pasted pictures and crops.

use super::brush::{self, Point, Stroke};
use super::sheet::Area;
use super::view::Tool;
use super::{Paint, files, letters};
use crate::gfx::Rect;
use crate::i18n;

const WHITE: brush::Paint = [255; 3];
/// The marker lets what is under it show.
const SEE_THROUGH: f32 = 0.4;
/// A crop smaller than this (in pixels) is a slip of the hand.
const SLIP: f32 = 3.0;

#[derive(Default)]
pub enum Action {
    #[default]
    None,
    Stroke(Stroke),
    Shape {
        from: Point,
    },
    /// `held`: still being dragged.
    Crop {
        from: Point,
        to: Point,
        held: bool,
    },
    /// Text being typed; `at`: its top left corner.
    Text {
        at: Point,
        text: String,
        size: (u32, u32),
    },
    /// A pasted picture that can still be moved. `grab`: where on it the mouse holds it.
    Float {
        size: (u32, u32),
        px: Vec<u8>,
        at: Point,
        grab: Option<Point>,
    },
}

impl Paint {
    /// Something waits for `Apply` or `Cancel`.
    pub(super) fn placing(&self) -> bool {
        matches!(self.action, Action::Text { .. } | Action::Float { .. } | Action::Crop { held: false, .. })
    }

    fn paint(&self) -> brush::Paint {
        [self.color as u8, (self.color >> 8) as u8, (self.color >> 16) as u8]
    }

    /// Mouse pressed on the picture; `p` is in its pixels and may lie outside it.
    pub(super) fn hand_down(&mut self, p: Point) {
        match &mut self.action {
            Action::Float { size, at, grab, .. } => {
                if p.0 >= at.0 && p.1 >= at.1 && p.0 < at.0 + size.0 as f32 && p.1 < at.1 + size.1 as f32 {
                    *grab = Some((p.0 - at.0, p.1 - at.1));
                    return;
                }
                return self.apply();
            }
            // A click elsewhere finishes the text; the next one begins another.
            Action::Text { .. } => return self.apply(),
            _ => {}
        }
        let (color, width) = (self.paint(), self.thick().unwrap_or(1.0));
        let (hand, shape) = (self.by_hand(p, width), brush::on_grid(p, width));
        match self.tool {
            Tool::Pen => self.action = Action::Stroke(Stroke::new(&mut self.sheet, hand, width, color, 1.0)),
            Tool::Marker => self.action = Action::Stroke(Stroke::new(&mut self.sheet, hand, width, color, SEE_THROUGH)),
            Tool::Eraser => self.action = Action::Stroke(Stroke::new(&mut self.sheet, hand, width, WHITE, 1.0)),
            Tool::Line | Tool::Arrow | Tool::Box | Tool::Ellipse => self.action = Action::Shape { from: shape },
            Tool::Fill => brush::fill(&mut self.sheet, p, color),
            Tool::Picker => self.pick(p),
            Tool::Crop => self.action = Action::Crop { from: self.inside(p), to: self.inside(p), held: true },
            // The line of text stands around the clicked height.
            Tool::Text => self.action = Action::Text { at: (p.0, p.1 - width * 0.6), text: String::new(), size: (0, width as u32) },
        }
        self.frame.dirty = true;
    }

    /// Seen enlarged, the hand is more exact than whole pixels; only a thin line still fills them.
    fn by_hand(&self, p: Point, width: f32) -> Point {
        if self.zoom <= 1.0 || width < 2.0 { brush::on_grid(p, width) } else { p }
    }

    fn inside(&self, p: Point) -> Point {
        (p.0.clamp(0.0, self.sheet.w as f32), p.1.clamp(0.0, self.sheet.h as f32))
    }

    pub(super) fn hand_moved(&mut self, p: Point, shift: bool) {
        let (color, width, end) = (self.paint(), self.thick().unwrap_or(1.0), self.inside(p));
        let hand = self.by_hand(p, width);
        match &mut self.action {
            Action::Stroke(s) => s.to(&mut self.sheet, hand),
            Action::Shape { from } => {
                if let Some(shape) = self.tool.shape() {
                    let p = brush::on_grid(p, width);
                    let to = if shift { brush::straight(shape, *from, p) } else { p };
                    brush::shape(&mut self.sheet, shape, *from, to, width, color);
                }
            }
            Action::Crop { to, held: true, .. } => *to = end,
            Action::Float { at, grab: Some(g), .. } => {
                *at = (p.0 - g.0, p.1 - g.1);
                self.show_float();
            }
            _ => return,
        }
        self.frame.dirty = true;
    }

    pub(super) fn hand_up(&mut self) {
        match &mut self.action {
            Action::Stroke(_) | Action::Shape { .. } => {
                self.sheet.finish();
                self.action = Action::None;
            }
            Action::Crop { from, to, held } => {
                *held = false;
                if (from.0 - to.0).abs() < SLIP || (from.1 - to.1).abs() < SLIP {
                    self.action = Action::None;
                }
            }
            Action::Float { grab, .. } => *grab = None,
            _ => return,
        }
        self.frame.dirty = true;
    }

    /// The mouse was taken away in the middle of a drag: half a stroke is dropped, what is being placed stays.
    pub(super) fn hand_lost(&mut self) {
        match &mut self.action {
            Action::Stroke(_) | Action::Shape { .. } | Action::Crop { held: true, .. } => self.cancel(),
            Action::Float { grab, .. } => *grab = None,
            _ => {}
        }
    }

    fn pick(&mut self, p: Point) {
        if p.0 >= 0.0 && p.1 >= 0.0 && p.0 < self.sheet.w as f32 && p.1 < self.sheet.h as f32 {
            let i = (p.1 as usize * self.sheet.w as usize + p.0 as usize) * 4;
            let c = &self.sheet.px[i..i + 3];
            self.color = (c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32;
        }
    }

    fn show_float(&mut self) {
        if let Action::Float { size, px, at, .. } = &self.action {
            brush::picture(&mut self.sheet, *size, px, *at);
        }
    }

    /// Draws the text again after a letter, the colour or the size changed.
    pub(super) fn show_text(&mut self) {
        let (color, tall) = (self.paint(), self.thick().unwrap_or(1.0));
        if let Action::Text { at, text, size } = &mut self.action {
            // Letters are measured with some room above and below them.
            let (s, mask) = letters::mask(text, tall * 1.33);
            *size = s;
            brush::stamp(&mut self.sheet, s, &mask, *at, color);
            self.frame.dirty = true;
        }
    }

    /// True if a text was being typed.
    pub(super) fn write(&mut self, c: Option<char>) -> bool {
        let Action::Text { text, .. } = &mut self.action else { return false };
        match c {
            Some(c) if text.chars().count() < 300 => text.push(c),
            Some(_) => {}
            None => text.truncate(crate::letters::before(text, text.len())),
        }
        self.show_text();
        true
    }

    /// Puts a picture on the sheet, still to be moved. An untouched sheet becomes the picture itself.
    pub(super) fn paste(&mut self, w: u32, h: u32, px: Vec<u8>) {
        self.apply();
        let whole = self.sheet.untouched() && self.path.is_none();
        let (wide, high) = if whole { (w, h) } else { (w.max(self.sheet.w), h.max(self.sheet.h)) };
        if !files::can_show(wide, high) {
            return self.say(i18n::t("tools.paint.too_large"));
        }
        if whole {
            self.sheet.replace(w, h, px);
            return self.fit(false);
        }
        // Where the user is looking, but inside the picture.
        let corner = self.on_picture((self.table().x + 20.0, self.table().y + 20.0));
        self.sheet.grow(w, h);
        let at = (corner.0.clamp(0.0, (self.sheet.w - w) as f32).round(), corner.1.clamp(0.0, (self.sheet.h - h) as f32).round());
        self.action = Action::Float { size: (w, h), px, at, grab: None };
        self.show_float();
        self.frame.dirty = true;
    }

    /// Finishes what is being placed or drawn.
    pub(super) fn apply(&mut self) {
        match std::mem::take(&mut self.action) {
            Action::Crop { from, to, held: false } => {
                if let Some(a) = Area::around(from, to, 0.0, self.sheet.size()) {
                    self.sheet.crop(a);
                    self.fit(false);
                }
            }
            Action::None => return,
            _ => self.sheet.finish(),
        }
        self.frame.dirty = true;
    }

    pub(super) fn cancel(&mut self) {
        let size = self.sheet.size();
        self.action = Action::None;
        self.sheet.give_up();
        if self.sheet.size() != size {
            self.fit(false);
        }
        self.frame.dirty = true;
    }

    /// Outline of what is being placed, in the window. `true`: the rest is to be darkened.
    pub(super) fn outline(&self) -> Option<(Rect, bool)> {
        let (a, b, dark) = match &self.action {
            Action::Crop { from, to, .. } => (*from, *to, true),
            Action::Float { size, at, .. } => (*at, (at.0 + size.0 as f32, at.1 + size.1 as f32), false),
            _ => return None,
        };
        let (a, b) = (self.in_window(a), self.in_window(b));
        Some((Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()), dark))
    }

    pub(super) fn caret(&self) -> Option<(f32, f32, f32)> {
        let Action::Text { at, size, .. } = &self.action else { return None };
        let tall = self.thick().unwrap_or(1.0);
        // The mask is a little wider than the letters.
        let end = if size.0 > 0 { size.0 as f32 - (tall * 1.33 / 6.0).floor() } else { 0.0 };
        let (x, y) = self.in_window((at.0 + end, at.1 + tall * 0.15));
        Some((x, y, (tall * 1.05 * self.zoom / self.frame.scale).max(8.0)))
    }
}
