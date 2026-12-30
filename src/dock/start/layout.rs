//! Where everything in the menu stands: the search box, below it the line with the page's title and buttons, the part
//! that scrolls and the bottom line.

use super::stack::{Block, GAP, HEADING, ROW, SIDE, Stack};
use super::*;
use crate::measure::NAME;
use crate::ruler;
use std::sync::OnceLock;

pub(super) const PAD: f32 = 16.0;
const FIELD: f32 = 40.0;
/// The line with the title and the space around it; the results of a search have no such line.
const HEAD: f32 = 52.0;
const NO_HEAD: f32 = 10.0;
const FOOT: f32 = 52.0;
/// What stays outside the scrolling area.
const AROUND: f32 = PAD + FIELD + HEAD + FOOT;
/// Normal and tallest menu.
pub const HEIGHT: f32 = AROUND + look::USUAL;
pub const MOST: f32 = AROUND + look::TALLEST;

/// Options side by side in a row, all together.
const CHOICES: f32 = 252.0;
/// Letters to the right of all programs.
const LETTERS: f32 = 22.0;

impl Menu {
    /// Height of the scrolling area below a title.
    fn usual_h(&self) -> f32 {
        let room = if self.room > 0.0 { self.room - AROUND } else { f32::MAX };
        self.look.body().min(room).max(look::LEAST)
    }

    fn head_h(&self) -> f32 {
        if self.searching() { NO_HEAD } else { HEAD }
    }

    /// Height of the scrolling area. The menu itself stays the same while searching.
    pub(super) fn body_h(&self) -> f32 {
        self.usual_h() + HEAD - self.head_h()
    }

    pub(super) fn body(&self, p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + PAD + FIELD + self.head_h(), self.look.inner(), self.body_h())
    }

    /// The search box: the whole of it, where it is typed, and the button at its end.
    pub(super) fn search_box(&self, p: Rect) -> (Rect, Rect, Rect) {
        let all = Rect::new(p.x + PAD, p.y + PAD, self.look.inner(), FIELD);
        (all, Rect { w: all.w - 42.0, ..all }, Rect::new(all.x + all.w - 38.0, all.y + 5.0, 30.0, 30.0))
    }

    /// Line of the title.
    pub(super) fn head_line(&self, p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + PAD + FIELD + 14.0, self.look.inner(), 30.0)
    }

    /// Buttons beside the title.
    pub(super) fn head(&self, p: Rect) -> Vec<(Rect, Part)> {
        if self.searching() {
            return Vec::new();
        }
        let line = self.head_line(p);
        let last = |part: Part| {
            let w = ruler::width(self.face(part).1, NAME).ceil() + 44.0;
            (Rect { x: line.x + line.w - w, w, ..line }, part)
        };
        let back = (Rect { w: 32.0, ..line }, Part::Back);
        match self.view {
            View::Home => {
                let all = last(Part::Everything);
                vec![(Rect { x: all.0.x - 40.0, w: 32.0, ..line }, Part::NewFolder), all]
            }
            View::All => vec![back],
            View::Folder(_) | View::Pick(_) => {
                let add = last(Part::AddApps);
                let x = line.x + 36.0;
                vec![back, (Rect { x, w: add.0.x - GAP - x, ..line }, Part::Name), add]
            }
            View::Options => vec![back, last(Part::Reset)],
        }
    }

    /// Icon and text of a button beside the title.
    pub(super) fn face(&self, part: Part) -> (char, &'static str) {
        match (part, self.view) {
            (Part::Everything, _) => (crate::tile::MORE, i18n::t("dock.start.draw.all_programs")),
            (Part::Reset, _) => ('\u{E7A7}', i18n::t("dock.start.draw.reset")),
            (_, View::Pick(_)) => ('\u{E73E}', i18n::t("dock.start.draw.done")),
            _ => ('\u{E710}', i18n::t("dock.start.draw.add_programs")),
        }
    }

    /// The bottom line: the user, places and power.
    pub(super) fn foot(&self, p: Rect) -> Vec<(Rect, Part)> {
        let y = p.y + p.h - FOOT + 4.0;
        let power = Rect::new(p.x + p.w - PAD - 36.0, y, 36.0, 36.0);
        // Closer together in the narrow menu, so the user's name still fits.
        let step = if self.look.inner() < 500.0 { 32.0 } else { 34.0 };
        let count = if self.look.places() { PLACES.len() } else { 0 };
        let first = power.x - 10.0 - count as f32 * step;
        let mut all = vec![(power, Part::Power)];
        all.extend((0..count).map(|i| (Rect::new(first + i as f32 * step, y, step, 36.0), Part::Place(i))));
        let x = p.x + PAD;
        all.push((Rect::new(x, y, (ruler::width(user(), NAME).ceil() + 56.0).min(first - 8.0 - x), 36.0), Part::User));
        all
    }

    /// Letters that lead to their place among all programs.
    pub(super) fn letters(&self, p: Rect) -> Vec<(Rect, Part)> {
        if self.view != View::All || self.searching() {
            return Vec::new();
        }
        let body = self.body(p);
        let firsts: Vec<usize> = (0..self.letters.len()).filter(|i| *i == 0 || self.letters[*i] != self.letters[*i - 1]).collect();
        let h = (body.h / firsts.len().max(1) as f32).min(18.0);
        let x = body.x + body.w - LETTERS + 6.0;
        firsts.into_iter().enumerate().map(|(at, i)| (Rect::new(x, body.y + at as f32 * h, LETTERS, h), Part::Letter(i))).collect()
    }

    /// Layout: background and clickable places. `bottom`: bottom edge of the menu.
    pub fn place(&self, middle: f32, bottom: f32) -> (Rect, Vec<(Rect, Part)>) {
        let (w, h) = (self.look.width(), AROUND + self.usual_h());
        let p = Rect::new((middle - w / 2.0).round(), bottom - h, w, h);
        let (body, (_, typed, options)) = (self.body(p), self.search_box(p));
        let mut parts = vec![(typed, Part::Field), (options, Part::Options)];
        parts.extend(self.head(p).into_iter().chain(self.letters(p)).chain(self.foot(p)));
        for b in self.blocks().0 {
            let What::Part(part) = b.what else { continue };
            // For one cut off at the edge, only the visible part is clickable.
            let (top, low) = ((body.y + b.r.y - self.top).max(body.y), (body.y + b.r.y + b.r.h - self.top).min(body.y + body.h));
            if low - top > 2.0 {
                parts.push((Rect::new(body.x + b.r.x, top, b.r.w, low - top), part));
            }
        }
        (p, parts)
    }

    /// Contents and height of the scrolling area.
    pub(super) fn blocks(&self) -> (Vec<Block>, f32) {
        let mut l = Stack { all: Vec::new(), y: 0.0, look: self.look };
        if self.searching() {
            l.lines(1, l.look.inner(), l.look.line(), (0..self.hits.len()).map(Part::Hit));
            if self.hits.is_empty() {
                l.note(if self.more || self.answered != self.query { i18n::t("dock.start.searching") } else { i18n::t("dock.start.no_results") });
            }
        } else if self.all.apps.is_empty() && self.view != View::Options {
            l.note(i18n::t("dock.start.reading_programs"));
        } else {
            match self.view {
                View::Home => self.home(&mut l),
                View::All => self.everything(&mut l),
                View::Folder(f) => {
                    let inside: Vec<Part> = self.pins.apps(f).iter().enumerate().filter(|(_, t)| self.at.contains_key(*t)).map(|(i, _)| Part::Inside(i)).collect();
                    if inside.is_empty() {
                        l.note(i18n::t("dock.start.this_folder_is_empty"));
                    }
                    l.grid(inside);
                }
                View::Pick(_) => {
                    let find = fold(self.text.trim());
                    let found: Vec<Part> = (0..self.all.apps.len()).filter(|i| find.is_empty() || fold(&self.all.apps[*i].name).contains(&find)).map(Part::Pick).collect();
                    if found.is_empty() {
                        l.note(i18n::t("dock.start.no_results"));
                    }
                    l.lines(l.look.lists(), l.look.inner(), l.look.row(), found.into_iter());
                }
                View::Options => self.options(&mut l),
            }
        }
        (l.all, l.y)
    }

    /// Pins that can be shown, by their index.
    fn shown_pins(&self) -> impl Iterator<Item = Part> {
        let shown = |p: &Pin| if let Pin::App(t) = p { self.at.contains_key(t) } else { true };
        self.pins.0.iter().enumerate().filter(move |(_, p)| shown(p)).map(|(i, _)| Part::Pin(i))
    }

    fn home(&self, l: &mut Stack) {
        let pins: Vec<Part> = self.shown_pins().collect();
        if pins.is_empty() {
            l.note(i18n::t("dock.start.right_click_a_program"));
        }
        l.grid(pins);
        let fresh = if self.look.fresh() { self.all.fresh.len() } else { 0 };
        let files = if self.look.files() { self.all.files.len() } else { 0 };
        let cards = [(i18n::t("dock.start.recently_added"), (0..fresh).map(Part::Fresh).collect()), (i18n::t("dock.start.recent_files"), (0..files).map(Part::File).collect())];
        l.recent(cards.into_iter().filter(|c: &(_, Vec<Part>)| !c.1.is_empty()).collect(), self.body_h());
    }

    fn everything(&self, l: &mut Stack) {
        let mut from = 0;
        while from < self.letters.len() {
            let c = self.letters[from];
            let n = self.letters[from..].iter().take_while(|x| **x == c).count();
            l.heading(c.to_string());
            l.lines(l.look.lists(), l.look.inner() - LETTERS, l.look.row(), (from..from + n).map(Part::All));
            from += n;
        }
    }

    fn options(&self, l: &mut Stack) {
        let (inner, w, h) = (l.look.inner(), l.look.cell_w(), l.look.cell_h());
        for (n, part) in self.shown_pins().take(l.look.columns()).enumerate() {
            l.put(n as f32 * w, w, h, What::Sample(part));
        }
        l.y += h + 4.0;
        l.card(look::ROWS.len());
        for (i, row) in look::ROWS.iter().enumerate() {
            let tray = inner - SIDE - CHOICES - 6.0;
            l.put(SIDE, tray - SIDE - 8.0, ROW, What::Label(row.name()));
            l.put(tray, CHOICES + 6.0, ROW, What::Tray);
            let n = row.choices().len();
            let w = CHOICES / n as f32;
            for c in 0..n {
                l.put(tray + 3.0 + c as f32 * w, w, ROW, What::Part(Part::Choice(i, c)));
            }
            l.y += ROW;
        }
        l.y += 10.0;
        l.card(l.look.on.len());
        for i in 0..l.look.on.len() {
            l.put(0.0, inner, ROW, What::Part(Part::Switch(i)));
            l.y += ROW;
        }
        // The shadow of the card is not cut.
        l.y += 4.0;
    }

    /// Where the list begins that belongs to a letter.
    pub(super) fn start_of(&self, first: usize) -> f32 {
        self.blocks().0.iter().find(|b| matches!(b.what, What::Part(Part::All(n)) if n == first)).map_or(0.0, |b| b.r.y - HEADING)
    }
}

/// Text in the search box and the folder's name.
pub(super) fn field_line(r: Rect) -> Rect {
    Rect::new(r.x + 42.0, r.y, r.w - 48.0, r.h)
}

pub(super) fn name_line(r: Rect) -> Rect {
    Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h)
}

pub(super) fn user() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| std::env::var("USERNAME").unwrap_or_default())
}
