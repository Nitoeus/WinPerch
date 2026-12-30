//! What leaves paint on the sheet: freehand strokes, shapes, filling, and masks such as letters.

use super::sheet::{Area, Sheet};
use crate::marks::{self, Canvas};

pub type Point = (f32, f32);
/// Blue, green, red.
pub type Paint = [u8; 3];

/// How far a colour may be from the one clicked and still be filled, per channel. Soft edges of a line are a mix
/// of two colours; this leaves only a thin rest of them.
const ALIKE: u8 = 40;

fn mixed(old: u8, new: u8, k: f32) -> u8 {
    (old as f32 + (new as f32 - old as f32) * k).round() as u8
}

/// The middle of a pixel for a line of uneven thickness, the seam between two for an even one: a straight line then ends
/// exactly where a pixel does, and its edges are sharp.
pub fn on_grid(p: Point, width: f32) -> Point {
    // A whole number that lost a hair in the reckoning must not fall to the pixel before.
    let one = |v: f32| if width.round() as u32 % 2 == 1 { (v + 0.01).floor() + 0.5 } else { (v + 0.01).round() };
    (one(p.0), one(p.1))
}

/// Distance from `p` to the line between `a` and `b`.
fn off_line(p: Point, a: Point, b: Point) -> f32 {
    let (d, q) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let long = d.0 * d.0 + d.1 * d.1;
    let k = if long > 0.0 { ((q.0 * d.0 + q.1 * d.1) / long).clamp(0.0, 1.0) } else { 0.0 };
    (q.0 - d.0 * k).hypot(q.1 - d.1 * k)
}

/// A freehand stroke. How much paint each pixel has is kept apart, so a see-through stroke crossing itself does not
/// get darker.
pub struct Stroke {
    mask: Vec<u8>,
    last: Point,
    width: f32,
    color: Paint,
    alpha: f32,
}

impl Stroke {
    pub fn new(s: &mut Sheet, at: Point, width: f32, color: Paint, alpha: f32) -> Self {
        let mut stroke = Self { mask: vec![0; s.w as usize * s.h as usize], last: at, width, color, alpha };
        stroke.to(s, at);
        stroke
    }

    pub fn to(&mut self, s: &mut Sheet, at: Point) {
        let from = std::mem::replace(&mut self.last, at);
        let half = self.width / 2.0;
        let Some(area) = Area::around(from, at, half + 1.0, s.size()) else { return };
        let w = s.w as usize;
        s.add(area, |px, shown| {
            for y in area.top as usize..area.bottom as usize {
                for x in area.left as usize..area.right as usize {
                    let k = (half + 0.5 - off_line((x as f32 + 0.5, y as f32 + 0.5), from, at)).clamp(0.0, 1.0);
                    let i = y * w + x;
                    let paint = (k * 255.0) as u8;
                    if paint > self.mask[i] {
                        self.mask[i] = paint;
                        (0..3).for_each(|c| shown[i * 4 + c] = mixed(px[i * 4 + c], self.color[c], k * self.alpha));
                    }
                }
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Line,
    Arrow,
    Box,
    Ellipse,
}

/// Tries a shape on the sheet in place of the last one tried.
pub fn shape(s: &mut Sheet, shape: Shape, a: Point, b: Point, width: f32, color: Paint) {
    // The head of an arrow is wider than its line.
    let more = if shape == Shape::Arrow { width * 4.0 } else { width } + 1.0;
    s.try_on(Area::around(a, b, more, s.size()), |c| match shape {
        Shape::Line => marks::paint(c, marks::area(c, a, b, width), color, |p| off_line(p, a, b) - width / 2.0),
        Shape::Arrow => marks::arrow(c, a, b, width, color),
        Shape::Box => marks::frame(c, a, b, width, color),
        Shape::Ellipse => ellipse(c, a, b, width, color),
    });
}

fn ellipse(c: &mut Canvas, a: Point, b: Point, width: f32, color: Paint) {
    let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let r = (((b.0 - a.0) / 2.0).abs().max(0.5), ((b.1 - a.1) / 2.0).abs().max(0.5));
    let place = marks::area(c, a, b, width);
    marks::paint(c, place, color, |p| {
        let p = (p.0 - middle.0, p.1 - middle.1);
        // Close to the true distance near the edge, which is all that is painted.
        let (k, slope) = ((p.0 / r.0).hypot(p.1 / r.1), (p.0 / (r.0 * r.0)).hypot(p.1 / (r.1 * r.1)));
        let far = if slope > 0.0 { k * (k - 1.0) / slope } else { -r.0.min(r.1) };
        far.abs() - width / 2.0
    });
}

/// The end of a shape drawn with Shift: lines go in steps of 45°, boxes and circles have equal sides.
pub fn straight(shape: Shape, a: Point, b: Point) -> Point {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if matches!(shape, Shape::Box | Shape::Ellipse) {
        let side = dx.abs().max(dy.abs());
        return (a.0 + side.copysign(dx), a.1 + side.copysign(dy));
    }
    let step = std::f32::consts::FRAC_PI_4;
    let (angle, long) = ((dy.atan2(dx) / step).round() * step, dx.hypot(dy));
    (a.0 + long * angle.cos(), a.1 + long * angle.sin())
}

/// Colours the area of one colour around the clicked pixel.
pub fn fill(s: &mut Sheet, at: Point, color: Paint) {
    let (w, h) = (s.w as usize, s.h as usize);
    if at.0 < 0.0 || at.1 < 0.0 || at.0 >= w as f32 || at.1 >= h as f32 {
        return;
    }
    s.drop_draft();
    let first = at.1 as usize * w + at.0 as usize;
    let base = [0, 1, 2].map(|c| s.px[first * 4 + c]);
    if base == color {
        return;
    }
    let mut seen = vec![false; w * h];
    let mut rows: Vec<std::ops::Range<usize>> = Vec::new();
    let mut next = vec![first];
    while let Some(i) = next.pop() {
        let alike = |i: usize, seen: &[bool]| !seen[i] && (0..3).all(|c| s.px[i * 4 + c].abs_diff(base[c]) <= ALIKE);
        if !alike(i, &seen) {
            continue;
        }
        let row = i / w * w;
        let (mut left, mut right) = (i, i + 1);
        while left > row && alike(left - 1, &seen) {
            left -= 1;
        }
        while right < row + w && alike(right, &seen) {
            right += 1;
        }
        seen[left..right].fill(true);
        rows.push(left..right);
        // One start for every separate piece in the rows above and below.
        for shift in [row.checked_sub(w), (row + w < w * h).then_some(row + w)].into_iter().flatten() {
            let mut inside = false;
            for x in left - row..right - row {
                let now = alike(shift + x, &seen);
                if now && !inside {
                    next.push(shift + x);
                }
                inside = now;
            }
        }
    }
    let part = |r: &std::ops::Range<usize>| Area { left: (r.start % w) as u32, top: (r.start / w) as u32, right: ((r.end - 1) % w) as u32 + 1, bottom: (r.start / w) as u32 + 1 };
    let edge = soft_edge(&s.px, (w, h), &rows, &seen, base, color);
    let reach = rows.iter().map(part).reduce(Area::join).map(|a| Area { left: a.left.saturating_sub(1), top: a.top.saturating_sub(1), right: (a.right + 1).min(s.w), bottom: (a.bottom + 1).min(s.h) });
    s.try_on(reach, |c| {
        for r in rows {
            c.px[r.start * 4..r.end * 4].chunks_exact_mut(4).for_each(|p| p[..3].copy_from_slice(&color));
        }
        edge.into_iter().for_each(|(i, p)| c.px[i * 4..i * 4 + 3].copy_from_slice(&p));
    });
    s.finish();
}

/// Pixels just outside the filled ones that are a mix of the old colour and what lies beyond: the old colour in them
/// becomes the new one, so no pale rim is left along a line.
fn soft_edge(px: &[u8], (w, h): (usize, usize), rows: &[std::ops::Range<usize>], filled: &[bool], base: Paint, color: Paint) -> Vec<(usize, Paint)> {
    let far = |i: usize| (0..3).map(|c| px[i * 4 + c].abs_diff(base[c])).max().unwrap_or(0);
    let around = |i: usize| {
        let (x, y) = (i % w, i / w);
        [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten()
    };
    let mut edge: Vec<usize> = rows.iter().cloned().flatten().flat_map(around).filter(|i| !filled[*i]).collect();
    edge.sort_unstable();
    edge.dedup();
    edge.into_iter()
        .filter_map(|i| {
            // The neighbour least like the old colour shows what it is mixed with.
            let beyond = around(i).map(far).max().unwrap_or(0).max(far(i));
            let old = 1.0 - far(i) as f32 / beyond.max(1) as f32;
            (old > 0.0).then(|| (i, [0, 1, 2].map(|c| (px[i * 4 + c] as f32 + (color[c] as f32 - base[c] as f32) * old).round().clamp(0.0, 255.0) as u8)))
        })
        .collect()
}

/// Tries a mask (how much paint each pixel gets) with its top left corner at `at`.
pub fn stamp(s: &mut Sheet, (w, h): (u32, u32), mask: &[u8], at: Point, color: Paint) {
    let at = (at.0.round(), at.1.round());
    let area = if w == 0 { None } else { Area::around(at, (at.0 + w as f32, at.1 + h as f32), 0.0, s.size()) };
    s.try_on(area, |c| {
        each(c, area, at, w, |p, i| (0..3).for_each(|n| p[n] = mixed(p[n], color[n], mask[i] as f32 / 255.0)));
    });
}

/// Tries another picture with its top left corner at `at`.
pub fn picture(s: &mut Sheet, (w, h): (u32, u32), px: &[u8], at: Point) {
    let at = (at.0.round(), at.1.round());
    let area = Area::around(at, (at.0 + w as f32, at.1 + h as f32), 0.0, s.size());
    s.try_on(area, |c| each(c, area, at, w, |p, i| p[..3].copy_from_slice(&px[i * 4..i * 4 + 3])));
}

/// Every pixel of the canvas in `area` with the index of the one lying on it, in something `w` wide placed at `at`.
fn each(c: &mut Canvas, area: Option<Area>, at: Point, w: u32, mut f: impl FnMut(&mut [u8], usize)) {
    let Some(a) = area else { return };
    for y in a.top..a.bottom {
        for x in a.left..a.right {
            let i = (y as i32 - at.1 as i32) as usize * w as usize + (x as i32 - at.0 as i32) as usize;
            f(&mut c.px[(y as usize * c.w as usize + x as usize) * 4..][..4], i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Paint = [0, 0, 255];

    fn at(s: &Sheet, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * s.w + x) * 4) as usize;
        s.px[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn a_see_through_stroke_does_not_darken_where_it_crosses_itself() {
        let mut s = Sheet::blank(60, 40);
        let mut k = Stroke::new(&mut s, (10.0, 20.0), 10.0, RED, 0.4);
        [(50.0, 20.0), (10.0, 20.0), (30.0, 5.0), (30.0, 35.0)].into_iter().for_each(|p| k.to(&mut s, p));
        s.finish();
        assert_eq!((at(&s, 20, 20), at(&s, 30, 20)), ([153, 153, 255, 255], [153, 153, 255, 255]));
        assert_eq!((at(&s, 20, 27), at(&s, 55, 39)), ([255; 4], [255; 4]));
        s.undo();
        assert!(s.px.iter().all(|v| *v == 255));
    }

    #[test]
    fn strokes_leaving_the_sheet_do_no_harm() {
        let mut s = Sheet::blank(20, 20);
        let mut k = Stroke::new(&mut s, (-50.0, -50.0), 6.0, RED, 1.0);
        k.to(&mut s, (10.0, 10.0));
        k.to(&mut s, (500.0, 10.0));
        s.finish();
        assert_eq!((at(&s, 10, 10), at(&s, 19, 10)), ([0, 0, 255, 255], [0, 0, 255, 255]));
        for kind in [Shape::Line, Shape::Arrow, Shape::Box, Shape::Ellipse] {
            shape(&mut s, kind, (-30.0, 5.0), (90.0, 300.0), 4.0, RED);
            shape(&mut s, kind, (5.0, 5.0), (5.0, 5.0), 4.0, RED);
        }
        picture(&mut s, (30, 30), &[9; 30 * 30 * 4], (-10.0, 12.0));
        stamp(&mut s, (3, 3), &[255; 9], (18.0, -1.0), RED);
        fill(&mut s, (-1.0, 0.0), RED);
    }

    #[test]
    fn shapes_are_hollow_and_stand_where_they_were_drawn() {
        for kind in [Shape::Box, Shape::Ellipse] {
            let mut s = Sheet::blank(100, 60);
            shape(&mut s, kind, (90.0, 50.0), (10.0, 10.0), 4.0, RED);
            s.finish();
            assert_eq!((at(&s, 50, 10), at(&s, 10, 30), at(&s, 50, 30)), ([0, 0, 255, 255], [0, 0, 255, 255], [255; 4]), "{kind:?}");
        }
    }

    #[test]
    fn straight_lines_have_sharp_edges() {
        for width in [1.0, 2.0, 5.0, 6.0] {
            for kind in [Shape::Line, Shape::Box] {
                let mut s = Sheet::blank(60, 40);
                shape(&mut s, kind, on_grid((9.999999, 10.0), width), on_grid((50.0, 30.0), width), width, RED);
                let mut flat = Sheet::blank(60, 40);
                shape(&mut flat, Shape::Line, on_grid((10.0, 20.0), width), on_grid((50.0, 20.0), width), width, RED);
                let s = if kind == Shape::Line { flat } else { s };
                // Down through the middle: every pixel is painted fully or not at all, as many as the line is thick.
                let column: Vec<u8> = (0..40).map(|y| s.shown[((y * 60 + 30) * 4) as usize]).collect();
                let painted = column.iter().filter(|v| **v == 0).count();
                assert_eq!((painted, column.iter().filter(|v| **v == 255).count()), (width as usize * if kind == Shape::Box { 2 } else { 1 }, 40 - painted), "{kind:?} {width} {column:?}");
            }
        }
    }

    #[test]
    fn filling_stops_at_a_line_and_passes_around_corners() {
        let mut s = Sheet::blank(80, 60);
        shape(&mut s, Shape::Ellipse, (10.0, 10.0), (60.0, 50.0), 3.0, [0; 3]);
        s.finish();
        fill(&mut s, (35.0, 30.0), RED);
        assert_eq!((at(&s, 35, 30), at(&s, 2, 2), at(&s, 75, 55)), ([0, 0, 255, 255], [255; 4], [255; 4]));
        fill(&mut s, (0.0, 0.0), [255, 0, 0]);
        // Outside is one piece all around the circle.
        assert_eq!((at(&s, 79, 59), at(&s, 0, 59), at(&s, 35, 30)), ([255, 0, 0, 255], [255, 0, 0, 255], [0, 0, 255, 255]));
        let before = s.px.clone();
        fill(&mut s, (0.0, 0.0), [255, 0, 0]);
        s.undo();
        s.redo();
        assert_eq!(s.px, before);
    }

    #[test]
    fn filling_leaves_no_pale_rim_along_a_line() {
        let mut s = Sheet::blank(80, 80);
        shape(&mut s, Shape::Ellipse, (10.0, 10.0), (70.0, 70.0), 5.0, [0; 3]);
        s.finish();
        fill(&mut s, (40.0, 40.0), [0; 3]);
        // Black inside a black circle: every pixel well inside its outer edge is black.
        let pale = (0..80 * 80).filter(|i| (*i as f32 % 80.0 - 39.5).hypot((*i / 80) as f32 - 39.5) < 30.0 && s.px[i * 4] > 40).count();
        assert_eq!(pale, 0);
        s.undo();
        assert_eq!(at(&s, 40, 40), [255; 4]);
    }

    #[test]
    fn shift_straightens() {
        assert_eq!(straight(Shape::Box, (10.0, 10.0), (0.0, 40.0)), (-20.0, 40.0));
        let end = straight(Shape::Line, (0.0, 0.0), (100.0, 8.0));
        assert!(end.1.abs() < 0.01 && end.0 > 100.0);
    }
}
