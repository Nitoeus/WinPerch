//! Where things stand in settings: sections on the left, the open one's cards on the right.

use super::rows::{Control, Group, Line};
use super::*;

const HIGH: f32 = 370.0;
/// The page with the space around them.
pub const HEIGHT: f32 = TOP_Y + HIGH + 12.0;

/// Sections under the name of what they are about; the first stands alone.
pub const NAV: [&[Section]; 4] = [
    &[Section::Look],
    &[Section::Perch, Section::Popups, Section::Tabs],
    &[Section::Dock, Section::Wave],
    &[Section::Screens, Section::Defaults, Section::General],
];
const NAV_H: f32 = 31.0;
const NAV_GAP: f32 = 2.0;
const NAV_TITLE: f32 = 22.0;

/// The open section, without its name and button above.
pub const BODY: Rect = Rect::new(LEFT + 136.0, TOP_Y + 34.0, INNER - 132.0, HIGH - 34.0);
const HEAD: Rect = Rect::new(BODY.x, TOP_Y, BODY.w, 26.0);
/// Space between the edge of a card and what is in it.
pub const SIDE: f32 = 14.0;
/// Name of a group, above its card.
pub const TITLE_H: f32 = 22.0;
/// Between two groups.
pub const GAP: f32 = 10.0;
pub const LINE_H: f32 = 40.0;

/// Places of the group names, by their index in `NAV`, and of the sections.
pub struct Nav {
    pub titles: Vec<(Rect, usize)>,
    pub items: Vec<(Rect, Section)>,
}

pub fn nav() -> Nav {
    let (mut titles, mut items, mut y) = (Vec::new(), Vec::new(), TOP_Y);
    for (g, all) in NAV.iter().enumerate() {
        if g > 0 {
            titles.push((Rect::new(LEFT + 6.0, y, 116.0, NAV_TITLE), g));
            y += NAV_TITLE;
        }
        for s in *all {
            items.push((Rect::new(LEFT - 4.0, y, 132.0, NAV_H), *s));
            y += NAV_H + NAV_GAP;
        }
    }
    Nav { titles, items }
}

pub fn head_title() -> Rect {
    Rect { x: HEAD.x + 2.0, w: 130.0, ..HEAD }
}

/// Puts the section back as it was at first.
pub fn head_button() -> Rect {
    Rect::new(HEAD.x + HEAD.w - 132.0, HEAD.y, 132.0, HEAD.h)
}

/// Between the two: what the button leaves alone.
pub fn head_note() -> Rect {
    let (title, button) = (head_title(), head_button());
    Rect::new(title.x + 60.0, HEAD.y, button.x - title.x - 70.0, HEAD.h)
}

/// The part of the section that scrolls. The preview of the sound bars stays above it.
pub fn view(s: Section) -> Rect {
    let used = if s == Section::Wave { wave::HEIGHT + GAP } else { 0.0 };
    Rect::new(BODY.x, BODY.y + used, BODY.w, BODY.h - used)
}

/// What of `r` is inside `view`; None when too little to click.
pub fn seen(r: Rect, view: Rect) -> Option<Rect> {
    let (top, low) = (r.y.max(view.y), (r.y + r.h).min(view.y + view.h));
    (low - top > 8.0).then_some(Rect { y: top, h: low - top, ..r })
}

/// A section laid out, scrolled to where it is.
#[derive(Default)]
pub struct Laid {
    pub titles: Vec<(Rect, String)>,
    pub cards: Vec<Rect>,
    pub rows: Vec<(Rect, Line)>,
    /// All of it, and the part above the view.
    pub high: f32,
    pub gone: f32,
}

pub fn laid(s: &Scene, all: Vec<Group>) -> Laid {
    let view = view(s.section);
    let mut l = Laid::default();
    let mut y = 0.0;
    for (i, g) in all.into_iter().enumerate() {
        y += if i > 0 { GAP } else { 0.0 };
        if !g.title.is_empty() {
            l.titles.push((Rect::new(view.x + 2.0, y, view.w - 4.0, TITLE_H), g.title));
            y += TITLE_H;
        }
        let from = y;
        for line in g.lines {
            let h = line.rows() as f32 * LINE_H;
            l.rows.push((Rect::new(view.x, y, view.w, h), line));
            y += h;
        }
        l.cards.push(Rect::new(view.x, from, view.w, y - from));
    }
    l.high = y;
    // While drawing, on its way there.
    l.gone = glide::to("gone", (s.top as f32 * LINE_H).min(y - view.h).max(0.0), glide::SCROLL).max(0.0);
    let down = view.y - l.gone;
    let all = l.titles.iter_mut().map(|t| &mut t.0).chain(&mut l.cards).chain(l.rows.iter_mut().map(|r| &mut r.0));
    all.for_each(|r| r.y += down);
    l
}

/// How far a section of this height scrolls, in rows.
pub fn last_top(s: Section, high: f32) -> usize {
    ((high - view(s).h).max(0.0) / LINE_H).ceil() as usize
}

/// Clickable places of a row.
pub fn places(r: Rect, l: &Line) -> Vec<(Rect, Act)> {
    match &l.control {
        Control::Switch(_, act) => vec![(r, *act)],
        Control::Pick(all) => all.iter().enumerate().map(|(i, p)| (pill(r, all.len(), i), p.2)).collect(),
        Control::Show(all, _) => all.iter().enumerate().map(|(i, p)| (picture(r, all.len(), i), p.2)).collect(),
        Control::Button(_, act) => vec![(button(r), *act)],
    }
}

/// Picture `i` of `n` with its name, below the title of the row.
pub fn picture(r: Rect, n: usize, i: usize) -> Rect {
    let w = (r.w - 2.0 * SIDE - (n as f32 - 1.0) * GAP) / n as f32;
    Rect::new(r.x + SIDE + i as f32 * (w + GAP), r.y + 27.0, w, 32.0 + sketch::NAME_H)
}

/// Control area aligned to the right edge, `w` wide.
pub fn right(r: Rect, w: f32, h: f32) -> Rect {
    Rect::new(r.x + r.w - SIDE - w, r.y + (r.h - h) / 2.0, w, h)
}

const PILL_W: f32 = 62.0;

/// Option `i` of `n`.
pub fn pill(r: Rect, n: usize, i: usize) -> Rect {
    let tray = tray(r, n);
    Rect::new(tray.x + 3.0 + i as f32 * PILL_W, tray.y + 3.0, PILL_W, tray.h - 6.0)
}

pub fn tray(r: Rect, n: usize) -> Rect {
    right(r, n as f32 * PILL_W + 6.0, 28.0)
}

pub fn button(r: Rect) -> Rect {
    right(r, 96.0, 28.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perch::view::tests::scene;

    #[test]
    fn every_section_is_offered_once() {
        let nav: Vec<Section> = nav().items.into_iter().map(|n| n.1).collect();
        assert_eq!(nav, SECTIONS);
    }

    #[test]
    fn the_end_of_every_section_can_be_reached() {
        for section in SECTIONS {
            let mut s = scene(View::Settings);
            s.section = section;
            s.top = last_top(section, laid(&s, rows::groups(&s)).high);
            let l = laid(&s, rows::groups(&s));
            let view = view(section);
            assert!(l.rows.last().is_none_or(|(r, _)| r.y + r.h <= view.y + view.h + 0.1), "{section:?}");
            s.top = 0;
            assert!(laid(&s, rows::groups(&s)).gone == 0.0);
        }
    }
}
