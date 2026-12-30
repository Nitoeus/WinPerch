//! What stands in the part of the menu that scrolls, put down from top to bottom.

use super::*;

pub(super) const HEADING: f32 = 32.0;
pub(super) const ROW: f32 = 36.0;
/// Space between the edge of a card and what is in it, and between two cards.
pub(super) const SIDE: f32 = 14.0;
pub(super) const GAP: f32 = 8.0;
/// Title of a card with recent items, and the space below its rows.
const CAPTION: f32 = 32.0;
const BELOW: f32 = 4.0;
/// Rows of such a card: at least this many, and more where there is room without scrolling.
const RECENT: std::ops::RangeInclusive<usize> = 4..=crate::recent::MOST;
/// In a menu narrower than this two cards do not fit side by side.
const TWO_CARDS: f32 = 440.0;

pub(super) enum What {
    /// Ground of a group of rows, the line between two of them and the ground of options side by side.
    Card,
    Split,
    Tray,
    Heading(String),
    /// Title of a card.
    Caption(&'static str),
    Note(&'static str),
    Label(&'static str),
    /// Sample that cannot be clicked.
    Sample(Part),
    Part(Part),
}

/// A part of the scrolling area; its place is relative to the area's top left.
pub(super) struct Block {
    pub r: Rect,
    pub what: What,
}

/// Lays out parts from top to bottom.
pub(super) struct Stack {
    pub all: Vec<Block>,
    pub y: f32,
    pub look: Look,
}

impl Stack {
    pub fn put(&mut self, x: f32, w: f32, h: f32, what: What) {
        self.all.push(Block { r: Rect::new(x, self.y, w, h), what });
    }

    pub fn heading(&mut self, text: String) {
        self.put(6.0, self.look.inner() - 120.0, HEADING, What::Heading(text));
        self.y += HEADING;
    }

    /// Ground of the next `rows` rows, with lines between them.
    pub fn card(&mut self, rows: usize) {
        let from = self.y;
        self.put(0.0, self.look.inner(), rows as f32 * ROW, What::Card);
        for i in 1..rows {
            self.y = from + i as f32 * ROW;
            self.put(SIDE, self.look.inner() - 2.0 * SIDE, 1.0, What::Split);
        }
        self.y = from;
    }

    /// Cards with a title and rows, side by side and equally high. `body_h`: how much is seen without scrolling.
    pub fn recent(&mut self, cards: Vec<(&'static str, Vec<Part>)>, body_h: f32) {
        let (inner, row) = (self.look.inner(), self.look.row());
        self.y += 6.0;
        let room = ((body_h - self.y - CAPTION - BELOW) / row) as usize;
        let most = room.clamp(*RECENT.start(), *RECENT.end());
        let across = if inner < TWO_CARDS { 1 } else { cards.len().max(1) };
        // A card alone is wide enough for two columns.
        let columns = if across == 1 && inner >= TWO_CARDS { 2 } else { 1 };
        let w = (inner + GAP) / across as f32 - GAP;
        for side in cards.chunks(across) {
            let rows = side.iter().map(|c| c.1.len().div_ceil(columns)).max().unwrap_or(0).min(most);
            for (i, (name, _)) in side.iter().enumerate() {
                let x = i as f32 * (w + GAP);
                self.put(x, w, CAPTION + rows as f32 * row + BELOW, What::Card);
                self.put(x + SIDE, w - 2.0 * SIDE, CAPTION, What::Caption(name));
            }
            self.y += CAPTION;
            // Row by row over all cards, so the arrow keys go across like the eye.
            let one = (w - 2.0 * BELOW) / columns as f32;
            for n in 0..rows {
                for (i, (_, parts)) in side.iter().enumerate() {
                    for (c, part) in parts.iter().skip(n * columns).take(columns).enumerate() {
                        self.put(i as f32 * (w + GAP) + BELOW + c as f32 * one, one, row, What::Part(*part));
                    }
                }
                self.y += row;
            }
            self.y += BELOW + GAP;
        }
    }

    pub fn note(&mut self, text: &'static str) {
        self.y += 24.0;
        self.put(0.0, self.look.inner(), 24.0, What::Note(text));
        self.y += 48.0;
    }

    pub fn grid(&mut self, parts: Vec<Part>) {
        self.tiles(self.look.columns(), self.look.cell_w(), self.look.cell_h(), parts.into_iter());
    }

    pub fn lines(&mut self, columns: usize, width: f32, h: f32, parts: impl Iterator<Item = Part>) {
        self.tiles(columns, width / columns as f32, h, parts);
    }

    fn tiles(&mut self, columns: usize, w: f32, h: f32, parts: impl Iterator<Item = Part>) {
        let mut n = 0;
        for part in parts {
            if n > 0 && n % columns == 0 {
                self.y += h;
            }
            self.put((n % columns) as f32 * w, w, h, What::Part(part));
            n += 1;
        }
        if n > 0 {
            self.y += h + 4.0;
        }
    }
}
