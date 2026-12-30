//! Text wrapped into lines, laid out piece by piece: after a change only the piece around it is laid out again, and
//! pieces out of sight wait until they are seen. So a long file is written on as fast as a short note.
//!
//! Places are in dips from the top left corner of the whole text.

use crate::checks::{self, OPEN};
use crate::gfx::{Font, Gfx, Layout, Rect};
use crate::letters;
use std::ops::Range;

const BODY: Font = Font::new(140, 400);
const TITLE: Font = Font::new(170, 600);
/// A piece ends with the line that passes this many bytes.
const PIECE: usize = 4096;
/// Side of a box to tick.
const BOX: f32 = 15.0;
/// Size of a line and an average letter, to guess the height of what has not been laid out.
const LINE_H: f32 = 18.6;
const LETTER_W: f32 = 7.2;

/// A box to tick; `at` and `end` of its line in units of the layout.
#[derive(Clone)]
pub struct Tick {
    /// Place of the box in its piece, in bytes.
    pub byte: usize,
    at: u32,
    end: u32,
    pub done: bool,
}

struct Piece {
    /// In bytes, with the line end it stops at. Only the last one stops without.
    len: usize,
    height: f32,
    layout: Option<Layout>,
    ticks: Vec<Tick>,
}

pub struct Blocks {
    all: Vec<Piece>,
    width: f32,
    /// The text of a file: no title and no boxes.
    plain: bool,
}

/// A laid out piece and where it stands.
pub struct Seen<'a> {
    pub layout: &'a Layout,
    pub ticks: &'a [Tick],
    /// Its text, without the line end it stops at.
    pub text: &'a str,
    pub from: usize,
    pub y: f32,
}

impl Seen<'_> {
    /// Places of the letters that lie in `r`, bytes of the whole text.
    pub fn places(&self, r: &Range<usize>) -> Vec<Rect> {
        let inside = |i: usize| units(&self.text[..i.clamp(self.from, self.from + self.text.len()) - self.from]);
        // The line end between two pieces has no layout of its own: it shows as a narrow mark after the last letter.
        let tail = (r.start <= self.from + self.text.len() && r.end > self.from + self.text.len()).then(|| self.layout.caret(units(self.text)));
        self.layout.places(inside(r.start)..inside(r.end)).into_iter().chain(tail).map(|p| Rect::new(p.x, p.y + self.y, p.w, p.h)).collect()
    }

    pub fn tick(&self, t: &Tick) -> Rect {
        let c = self.layout.caret(t.at);
        Rect::new(c.x, self.y + c.y + (c.h - BOX) / 2.0, BOX, BOX)
    }

    /// Letters of the ticked lines, in units of the layout.
    pub fn done(&self) -> Vec<Range<u32>> {
        self.ticks.iter().filter(|t| t.done).map(|t| t.at..t.end).collect()
    }
}

impl Blocks {
    pub fn new(text: &str, plain: bool) -> Self {
        let mut b = Self { all: Vec::new(), width: 1.0, plain };
        b.all = b.cut(text);
        b
    }

    fn cut(&self, mut text: &str) -> Vec<Piece> {
        let mut all = Vec::new();
        while text.len() > PIECE {
            // The mark is at the end of a line, so between two letters.
            let Some(n) = text.as_bytes()[PIECE..].iter().position(|b| *b == b'\n').map(|n| PIECE + n + 1) else { break };
            all.push(self.piece(&text[..n]));
            text = &text[n..];
        }
        all.push(self.piece(text));
        all
    }

    fn piece(&self, text: &str) -> Piece {
        Piece { len: text.len(), height: self.guess(text), layout: None, ticks: Vec::new() }
    }

    fn guess(&self, text: &str) -> f32 {
        text.strip_suffix('\n').unwrap_or(text).split('\n').map(|l| (l.len() as f32 * LETTER_W / self.width).ceil().max(1.0) * LINE_H).sum()
    }

    /// `old` was replaced by `new` bytes; `text`: how it is now.
    pub fn changed(&mut self, text: &str, old: Range<usize>, new: usize) {
        let ((a, from), (b, _)) = (self.of(old.start), self.of(old.end));
        let len = self.all[a..=b].iter().map(|p| p.len).sum::<usize>() - old.len() + new;
        let now = &text[from..from + len];
        let mut pieces = if len > 2 * PIECE { self.cut(now) } else { vec![self.piece(now)] };
        // Only the last piece of all may be empty: it is the line after the last line end.
        if b + 1 < self.all.len() && pieces.len() > 1 && pieces.last().is_some_and(|p| p.len == 0) {
            pieces.pop();
        }
        self.all.splice(a..=b, pieces);
    }

    /// The piece a place in the text is in, and where that begins.
    fn of(&self, byte: usize) -> (usize, usize) {
        let mut from = 0;
        for (i, p) in self.all.iter().enumerate() {
            if byte < from + p.len || i + 1 == self.all.len() {
                return (i, from);
            }
            from += p.len;
        }
        (0, 0)
    }

    pub fn set_width(&mut self, text: &str, width: f32) {
        if self.width != width {
            self.width = width;
            self.all = self.cut(text);
        }
    }

    pub fn height(&self) -> f32 {
        self.all.iter().map(|p| p.height).sum()
    }

    fn y(&self, i: usize) -> f32 {
        self.all[..i].iter().map(|p| p.height).sum()
    }

    /// Lays out one piece. Tells by how much its height was guessed wrong.
    fn lay(&mut self, g: &mut Gfx, text: &str, i: usize, from: usize) -> f32 {
        if self.all[i].layout.is_some() {
            return 0.0;
        }
        let one = self.all.len() == 1;
        let part = &text[from..from + self.all[i].len];
        let part = if i + 1 < self.all.len() { part.trim_end_matches('\n').len().max(part.len() - 1) } else { part.len() };
        let part = &text[from..from + part];
        let first = part.find('\n');
        // An empty last line is as high as the text around it.
        let (body, head) = match first {
            _ if self.plain || i > 0 => (BODY, (0, BODY)),
            None if one => (TITLE, (0, TITLE)),
            _ => (BODY, (units(&part[..first.unwrap_or(part.len())]), TITLE)),
        };
        let (shown, ticks) = if self.plain { (None, Vec::new()) } else { ticks(part) };
        let Ok(l) = g.layout(shown.as_deref().unwrap_or(part), self.width, body, head) else { return 0.0 };
        ticks.iter().filter(|t| t.done).for_each(|t| l.strike(t.at + 2..t.end));
        let p = &mut self.all[i];
        let wrong = l.height - p.height;
        (p.height, p.ticks, p.layout) = (l.height, ticks, Some(l));
        wrong
    }

    fn seen<'a>(&'a self, text: &'a str, i: usize, from: usize) -> Option<Seen<'a>> {
        let p = &self.all[i];
        let len = if i + 1 < self.all.len() { p.len - 1 } else { p.len };
        Some(Seen { layout: p.layout.as_ref()?, ticks: &p.ticks, text: &text[from..from + len], from, y: self.y(i) })
    }

    /// Place of the caret before this byte.
    pub fn caret(&mut self, g: &mut Gfx, text: &str, byte: usize) -> Rect {
        let (i, from) = self.of(byte);
        self.lay(g, text, i, from);
        self.seen(text, i, from).map_or(Rect::new(0.0, 0.0, 0.0, 16.0), |s| {
            let c = s.layout.caret(units(&s.text[..byte - from]));
            Rect::new(c.x, c.y + s.y, c.w, c.h)
        })
    }

    /// The caret place closest to a point, in bytes.
    pub fn near(&mut self, g: &mut Gfx, text: &str, x: f32, y: f32) -> usize {
        let y = y.max(0.0);
        let (i, from) = self.at(y);
        self.lay(g, text, i, from);
        let last = i + 1 == self.all.len();
        let Some(s) = self.seen(text, i, from) else { return from };
        if last && y >= s.y + s.layout.height {
            return text.len();
        }
        let unit = s.layout.at(x, y - s.y);
        let below = s.layout.caret(unit).y > y - s.y;
        let to = byte(s.text, unit);
        // The end of a line that goes on below is also the start of the next one: this one was meant.
        from + if below && to > 0 { letters::before(s.text, to) } else { to }
    }

    /// The piece at a height, and where it begins in the text.
    fn at(&self, y: f32) -> (usize, usize) {
        let (mut top, mut from) = (0.0, 0);
        for (i, p) in self.all.iter().enumerate() {
            if y < top + p.height || i + 1 == self.all.len() {
                return (i, from);
            }
            (top, from) = (top + p.height, from + p.len);
        }
        (0, 0)
    }

    /// Lays out what can be seen from `top` on. Gives `top` back so that what is there stays in place.
    pub fn show(&mut self, g: &mut Gfx, text: &str, mut top: f32, height: f32) -> f32 {
        let (mut i, mut from) = self.at(top);
        let mut y = self.y(i);
        while i < self.all.len() && y < top + height {
            let wrong = self.lay(g, text, i, from);
            if y < top && self.all[i].height > 0.0 {
                top = (top + wrong).max(y);
            }
            y += self.all[i].height;
            from += self.all[i].len;
            i += 1;
        }
        top
    }

    /// The pieces laid out between two heights.
    pub fn between<'a>(&'a self, text: &'a str, top: f32, bottom: f32) -> impl Iterator<Item = Seen<'a>> {
        let (mut from, mut y) = (0, 0.0);
        let places: Vec<(usize, usize)> = self.all.iter().enumerate().filter_map(|(i, p)| {
            let here = (from, y);
            (from, y) = (from + p.len, y + p.height);
            (y >= top && here.1 <= bottom).then_some((i, here.0))
        }).collect();
        places.into_iter().filter_map(move |(i, from)| self.seen(text, i, from))
    }
}

/// The text as it is laid out, if it has boxes: they are drawn by us, so only their room is left.
fn ticks(text: &str) -> (Option<String>, Vec<Tick>) {
    let (mut all, mut byte, mut unit) = (Vec::new(), 0, 0);
    for line in text.split_inclusive('\n') {
        let long = units(line);
        if let Some(c) = checks::of(line.trim_end_matches('\n')) {
            // Only blanks come before it.
            let at = unit + c.indent as u32;
            all.push(Tick { byte: byte + c.indent, at, end: unit + long - line.ends_with('\n') as u32, done: c.done });
        }
        byte += line.len();
        unit += long;
    }
    if all.is_empty() {
        return (None, all);
    }
    let mut shown = text.to_string();
    for t in &all {
        // As long as the box in every way of counting.
        shown.replace_range(t.byte..t.byte + OPEN.len_utf8(), "\u{2003}");
    }
    (Some(shown), all)
}

/// Windows counts text in UTF-16 units.
fn units(s: &str) -> u32 {
    s.chars().map(char::len_utf16).sum::<usize>() as u32
}

fn byte(s: &str, unit: u32) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n >= unit {
            return i;
        }
        n += c.len_utf16() as u32;
    }
    s.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_and_bytes_agree() {
        let s = "a🎂ğb";
        for (i, _) in s.char_indices().chain([(s.len(), ' ')]) {
            assert_eq!(byte(s, units(&s[..i])), i);
        }
    }

    #[test]
    fn boxes_are_found_where_the_layout_has_them() {
        let text = "🎂 gün\n☐ süt\n  ☑ çay 🍞\n☐son";
        let (shown, all) = ticks(text);
        let shown = shown.unwrap();
        assert_eq!((shown.len(), units(&shown)), (text.len(), units(text)));
        let found: Vec<_> = all.iter().map(|t| (t.byte, t.done, byte(text, t.at), &text[t.byte..byte(text, t.end)])).collect();
        assert_eq!(found, [(10, false, 10, "☐ süt"), (21, true, 21, "☑ çay 🍞")]);
        assert!(ticks("düz").0.is_none());
    }

    /// However it is changed, the pieces are together the text, and all but the last end with a line.
    #[test]
    fn pieces_follow_every_change() {
        let mut text = "a line\n".repeat(3000);
        let mut b = Blocks::new(&text, true);
        assert!(b.all.len() > 5);
        let right = |b: &Blocks, text: &str| {
            let mut from = 0;
            for (i, p) in b.all.iter().enumerate() {
                assert!(i + 1 == b.all.len() || (p.len > 0 && text[..from + p.len].ends_with('\n')), "{i}");
                from += p.len;
            }
            assert_eq!(from, text.len());
        };
        right(&b, &text);
        let first = b.all[0].len;
        let long = "yeni\n".repeat(4000);
        for (old, new) in [(0..0, "a"), (first..first + 1, ""), (first + 5..20_000, "x"), (9..9, &*long), (text.len() - 9_000..text.len() - 1, ""), (3..3, "\n\n")] {
            text.replace_range(old.clone(), new);
            b.changed(&text, old, new.len());
            right(&b, &text);
        }
        // A line longer than two pieces, with others after it.
        let mut wide = format!("{}\nend\n", "x".repeat(9_000));
        let mut c = Blocks::new(&wide, true);
        wide.insert(50, 'y');
        c.changed(&wide, 50..50, 1);
        right(&c, &wide);
        let all = 0..text.len();
        text.clear();
        b.changed(&text, all, 0);
        assert!(b.all.len() == 1 && b.all[0].len == 0);
        text.push('\n');
        b.changed(&text, 0..0, 1);
        right(&b, &text);
        // Only what was touched is laid out again.
        let mut b = Blocks::new(&long, true);
        b.all.iter_mut().for_each(|p| p.height = 1.0);
        b.changed(&long, 9_000..9_000, 0);
        assert_eq!(b.all.iter().filter(|p| p.height != 1.0).count(), 1);
    }
}