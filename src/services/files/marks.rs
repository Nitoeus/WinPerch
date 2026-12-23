//! Drawing on a picture's pixels: arrow, box and blur. The same code draws the preview and the saved picture, so
//! what is seen is what is saved.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Arrow,
    Box,
    Blur,
}

/// `from` and `to`: where the drag began and ended, in the picture's own pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    pub shape: Shape,
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// Blue, green, red.
    pub color: [u8; 3],
}

/// Opaque pixels, top to bottom, 4 bytes each.
pub struct Canvas<'a> {
    pub w: u32,
    pub h: u32,
    pub px: &'a mut [u8],
}

type Point = (f32, f32);

/// Line thickness that looks the same on small and large pictures.
fn thickness(w: f32, h: f32) -> f32 {
    (w.max(h) / 320.0).clamp(3.0, 14.0)
}

/// `scale`: size of this canvas relative to the original picture.
pub fn draw(c: &mut Canvas, m: &Mark, scale: f32) {
    let at = |p: Point| (p.0 * scale, p.1 * scale);
    let (a, b) = (at(m.from), at(m.to));
    let line = thickness(c.w as f32 / scale, c.h as f32 / scale) * scale;
    match m.shape {
        Shape::Arrow => arrow(c, a, b, line, m.color),
        Shape::Box => frame(c, a, b, line, m.color),
        Shape::Blur => blur(c, a, b, scale),
    }
}

/// Corners in order, whichever way it was dragged.
fn sorted(a: Point, b: Point) -> (Point, Point) {
    ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)))
}

/// Pixels between the two corners, `more` wider on each side, that are inside the picture.
pub fn area(c: &Canvas, a: Point, b: Point, more: f32) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    let (low, high) = sorted(a, b);
    let span = |from: f32, to: f32, most: u32| (from - more).floor().clamp(0.0, most as f32) as usize..(to + more).ceil().clamp(0.0, most as f32) as usize;
    (span(low.0, high.0, c.w), span(low.1, high.1, c.h))
}

/// Paints where `far` (distance to the edge of the shape, negative inside) says so, with soft edges.
pub fn paint(c: &mut Canvas, (xs, ys): (std::ops::Range<usize>, std::ops::Range<usize>), color: [u8; 3], far: impl Fn(Point) -> f32) {
    for y in ys {
        for x in xs.clone() {
            let k = (0.5 - far((x as f32 + 0.5, y as f32 + 0.5))).clamp(0.0, 1.0);
            if k > 0.0 {
                let p = &mut c.px[(y * c.w as usize + x) * 4..][..3];
                p.iter_mut().zip(color).for_each(|(p, new)| *p = (*p as f32 + (new as f32 - *p as f32) * k).round() as u8);
            }
        }
    }
}

fn dot(a: Point, b: Point) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

pub fn arrow(c: &mut Canvas, a: Point, b: Point, line: f32, color: [u8; 3]) {
    let long = (b.0 - a.0).hypot(b.1 - a.1);
    if long < 1.0 {
        return;
    }
    let along = ((b.0 - a.0) / long, (b.1 - a.1) / long);
    // The head of a short arrow shrinks with it.
    let head = (line * 5.0).min(long * 0.7);
    let half = head * 0.55;
    let line = line.min(head / 2.0);
    let place = area(c, a, b, half + line);
    paint(c, place, color, |p| {
        // In the arrow's own axes: `x` from the tail to the tip, `y` sideways.
        let from = (p.0 - a.0, p.1 - a.1);
        let (x, y) = (dot(from, along), dot(from, (-along.1, along.0)).abs());
        let shaft_end = long - head * 0.9;
        let shaft = (x - x.clamp(line / 2.0, shaft_end.max(line / 2.0))).hypot(y) - line / 2.0;
        // Two sides of the head: its back and the slope down to the tip.
        let slope = ((x - long) * half + y * head) / head.hypot(half);
        shaft.min(slope.max(long - head - x))
    });
}

pub fn frame(c: &mut Canvas, a: Point, b: Point, line: f32, color: [u8; 3]) {
    let (low, high) = sorted(a, b);
    let middle = ((low.0 + high.0) / 2.0, (low.1 + high.1) / 2.0);
    let round = (line * 1.5).min((high.0 - low.0) / 2.0).min((high.1 - low.1) / 2.0);
    let half = ((high.0 - low.0) / 2.0 - round, (high.1 - low.1) / 2.0 - round);
    let place = area(c, a, b, line);
    paint(c, place, color, |p| {
        let q = ((p.0 - middle.0).abs() - half.0, (p.1 - middle.1).abs() - half.1);
        let edge = q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - round;
        edge.abs() - line / 2.0
    });
}

/// Keeps only the average of large tiles and blends between them. The tiles are larger than letters: what was
/// written cannot be worked out again.
fn blur(c: &mut Canvas, a: Point, b: Point, scale: f32) {
    let (xs, ys) = area(c, a, b, 0.0);
    if xs.is_empty() || ys.is_empty() {
        return;
    }
    let (w, h) = (xs.len(), ys.len());
    let least = (24.0 * scale).max(4.0);
    let tile = (w.min(h) as f32 / 2.0).clamp(least, least.max(64.0 * scale));
    let (columns, rows) = ((w as f32 / tile).ceil() as usize, (h as f32 / tile).ceil() as usize);
    let mut sums = vec![[0u32; 4]; columns * rows];
    let of = |i: usize| (i as f32 / tile) as usize;
    for y in 0..h {
        for x in 0..w {
            let p = &c.px[((ys.start + y) * c.w as usize + xs.start + x) * 4..][..3];
            let sum = &mut sums[of(y).min(rows - 1) * columns + of(x).min(columns - 1)];
            (0..3).for_each(|i| sum[i] += p[i] as u32);
            sum[3] += 1;
        }
    }
    let mean: Vec<[f32; 3]> = sums.iter().map(|s| [0, 1, 2].map(|i| s[i] as f32 / s[3].max(1) as f32)).collect();
    // The two nearest tile centres and how close the second is.
    let near = |i: usize, n: usize| {
        let v = ((i as f32 + 0.5) / tile - 0.5).clamp(0.0, (n - 1) as f32);
        (v as usize, (v as usize + 1).min(n - 1), v.fract())
    };
    for y in 0..h {
        let (top, low, down) = near(y, rows);
        for x in 0..w {
            let (left, right, side) = near(x, columns);
            let p = &mut c.px[((ys.start + y) * c.w as usize + xs.start + x) * 4..][..3];
            for i in 0..3 {
                let row = |r: usize| mean[r * columns + left][i] * (1.0 - side) + mean[r * columns + right][i] * side;
                p[i] = (row(top) * (1.0 - down) + row(low) * down).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 3] = [0, 0, 255];

    fn drawn(w: u32, h: u32, px: &[u8], m: Mark) -> Vec<u8> {
        let mut px = px.to_vec();
        draw(&mut Canvas { w, h, px: &mut px }, &m, 1.0);
        px
    }

    fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    }

    fn mark(shape: Shape, from: Point, to: Point) -> Mark {
        Mark { shape, from, to, color: RED }
    }

    #[test]
    fn an_arrow_points_where_the_drag_ended() {
        let white = vec![255u8; 200 * 100 * 4];
        let px = drawn(200, 100, &white, mark(Shape::Arrow, (20.0, 50.0), (180.0, 50.0)));
        assert_eq!((at(&px, 200, 60, 50), at(&px, 200, 172, 50)), (RED, RED));
        // Wide near the head, thin at the tail, nothing past the tip.
        assert_eq!((at(&px, 200, 167, 55), at(&px, 200, 40, 55), at(&px, 200, 184, 50)), (RED, [255; 3], [255; 3]));
    }

    #[test]
    fn a_box_is_hollow_whichever_way_it_is_dragged() {
        let white = vec![255u8; 100 * 100 * 4];
        let one = drawn(100, 100, &white, mark(Shape::Box, (20.0, 20.0), (80.0, 70.0)));
        assert_eq!(one, drawn(100, 100, &white, mark(Shape::Box, (80.0, 70.0), (20.0, 20.0))));
        assert_eq!((at(&one, 100, 50, 20), at(&one, 100, 50, 45), at(&one, 100, 50, 10)), (RED, [255; 3], [255; 3]));
    }

    #[test]
    fn blur_leaves_no_letter_and_touches_nothing_outside() {
        // Black and white stripes 3 wide, like the strokes of letters.
        let px: Vec<u8> = (0..200 * 60).flat_map(|i| if i % 200 / 3 % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] }).collect();
        let done = drawn(200, 60, &px, mark(Shape::Blur, (40.0, 10.0), (160.0, 50.0)));
        let inside: Vec<u8> = (42..158).map(|x| at(&done, 200, x, 30)[0]).collect();
        assert!(inside.iter().max().unwrap() - inside.iter().min().unwrap() < 30, "{inside:?}");
        assert!((0..60).all(|y| (0..200).filter(|x| !(40..160).contains(x) || !(10..50).contains(&y)).all(|x| at(&done, 200, x, y) == at(&px, 200, x, y))));
    }

    #[test]
    fn marks_beyond_the_picture_do_no_harm() {
        let white = vec![255u8; 50 * 40 * 4];
        for shape in [Shape::Arrow, Shape::Box, Shape::Blur] {
            for (a, b) in [((-90.0, -90.0), (500.0, 500.0)), ((60.0, 60.0), (90.0, 90.0)), ((10.0, 10.0), (10.0, 10.0)), ((49.5, 0.0), (50.0, 0.4))] {
                for scale in [0.1, 1.0] {
                    let mut px = white.clone();
                    draw(&mut Canvas { w: 50, h: 40, px: &mut px }, &mark(shape, a, b), scale);
                    assert!(px.iter().skip(3).step_by(4).all(|a| *a == 255));
                }
            }
        }
    }
}
