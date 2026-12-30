//! A single line of typed text with a caret: clicking puts the caret between letters, the arrow keys move it.

use crate::gfx::{Color, Font, Gfx, Rect};
use crate::letters;
use std::cell::Cell;
use std::ops::Deref;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Default, Debug)]
pub struct Input {
    text: String,
    /// Place of the caret in bytes; always between two letters.
    at: usize,
    /// How much of a long text is hidden to the left; follows the caret while drawing.
    shift: Cell<f32>,
}

impl Deref for Input {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl<T: Into<String>> From<T> for Input {
    /// The caret stands at the end.
    fn from(text: T) -> Self {
        let text = text.into();
        Self { at: text.len(), text, shift: Cell::default() }
    }
}

impl Input {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Writes at the caret; letters beyond `most` are dropped. True if anything was written.
    pub fn write(&mut self, new: impl IntoIterator<Item = char>, most: usize) -> bool {
        let room = most.saturating_sub(self.text.chars().count());
        let new: String = new.into_iter().filter(|c| !c.is_control()).take(room).collect();
        self.text.insert_str(self.at, &new);
        self.at += new.len();
        !new.is_empty()
    }

    /// Deletes the letter before the caret. False if there is none.
    pub fn erase(&mut self) -> bool {
        let to = self.at;
        self.at = self.before();
        self.text.replace_range(self.at..to, "");
        self.at != to
    }

    fn before(&self) -> usize {
        letters::before(&self.text, self.at)
    }

    fn after(&self) -> usize {
        letters::after(&self.text, self.at)
    }

    /// Start of the word to the left, or of the next one to the right.
    fn word(&self, right: bool) -> usize {
        if right {
            let rest = &self.text[self.at..];
            let gap = rest.find(' ').unwrap_or(rest.len());
            return self.at + rest[gap..].find(|c| c != ' ').map_or(rest.len(), |n| gap + n);
        }
        self.text[..self.at].trim_end_matches(' ').rfind(' ').map_or(0, |i| i + 1)
    }

    /// Moves the caret or deletes forward. False if the key is not one of these.
    pub fn key(&mut self, key: VIRTUAL_KEY, ctrl: bool) -> bool {
        match key {
            VK_LEFT => self.at = if ctrl { self.word(false) } else { self.before() },
            VK_RIGHT => self.at = if ctrl { self.word(true) } else { self.after() },
            VK_HOME => self.at = 0,
            VK_END => self.at = self.text.len(),
            VK_DELETE => {
                let to = if ctrl { self.word(true) } else { self.after() };
                self.text.replace_range(self.at..to, "");
            }
            _ => return false,
        }
        true
    }

    /// Puts the caret at the clicked place; `x` is measured from the left end of the line.
    pub fn click(&mut self, g: &mut Gfx, font: Font, x: f32) {
        let x = x + self.shift.get();
        self.at = nearest(&self.text, x, |s| g.width(s, font));
    }

    /// What can be typed here; shown while nothing is, a little away from the caret.
    pub fn hint(&self, g: &mut Gfx, text: &str, line: Rect, font: Font, ink: Color) {
        if self.text.is_empty() {
            g.text(text, Rect::new(line.x + 5.0, line.y, line.w - 5.0, line.h), font, ink);
        }
    }

    /// Draws the text and, if `caret` has a colour, the caret. The place of the caret is always in view.
    pub fn draw(&self, g: &mut Gfx, line: Rect, font: Font, ink: Color, caret: Option<Color>) {
        let (all, here) = (g.width(&self.text, font), g.width(&self.text[..self.at], font));
        let shift = scrolled(self.shift.get(), all, here, line.w - 4.0);
        self.shift.set(shift);
        let text = Rect::new(line.x - shift, line.y, all + 8.0, line.h);
        if all > line.w - 4.0 {
            g.push_clip(line, 0.0);
            g.text(&self.text, text, font, ink);
            g.pop_clip();
        } else {
            g.text(&self.text, text, font, ink);
        }
        if let Some(c) = caret {
            g.fill(Rect::new(line.x + here - shift + 0.5, line.y + (line.h - font.caret()) / 2.0, 1.5, font.caret()), 0.7, c);
        }
    }
}

/// Scrolls only as much as needed to see the caret, and leaves no gap at the end.
fn scrolled(now: f32, all: f32, caret: f32, room: f32) -> f32 {
    now.min(caret).max(caret - room).min(all - room).max(0.0)
}

/// The gap between letters closest to `x`.
fn nearest(text: &str, x: f32, mut width: impl FnMut(&str) -> f32) -> usize {
    let mut last = (0, 0.0);
    while last.0 < text.len() {
        let i = letters::after(text, last.0);
        let w = width(&text[..i]);
        if w >= x {
            return if x - last.1 < w - x { last.0 } else { i };
        }
        last = (i, w);
    }
    last.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter 10 wide.
    fn wide(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_click_lands_between_the_nearest_letters() {
        let at = |x| nearest("müzik", x, wide);
        assert_eq!((at(-5.0), at(4.0), at(6.0), at(21.0), at(999.0)), (0, 0, 1, 3, 6));
        assert_eq!(nearest("", 30.0, wide), 0);
    }

    #[test]
    fn typing_and_deleting_happen_at_the_caret() {
        let mut t = Input::from("müik");
        t.at = nearest(&t, 20.0, wide);
        assert!(t.write(['z'], 60) && &*t == "müzik");
        assert!(t.erase() && t.erase() && &*t == "mik");
        assert!(t.key(VK_DELETE, false) && &*t == "mk");
        t.key(VK_HOME, false);
        assert!(!t.erase() && &*t == "mk");
        t.key(VK_END, false);
        t.key(VK_DELETE, false);
        assert!(t.write("abc\n".chars(), 4) && &*t == "mkab");
        assert!(!t.write(['x'], 4) && !t.key(VK_UP, false));
    }

    #[test]
    fn ctrl_jumps_over_words() {
        let mut t = Input::from("bir iki  üç");
        let mut stops = |key| {
            t.key(key, true);
            t.at
        };
        assert_eq!([stops(VK_LEFT), stops(VK_LEFT), stops(VK_LEFT), stops(VK_LEFT)], [9, 4, 0, 0]);
        assert_eq!([stops(VK_RIGHT), stops(VK_RIGHT), stops(VK_RIGHT)], [4, 9, 13]);
    }

    #[test]
    fn a_long_text_follows_the_caret() {
        assert_eq!(scrolled(0.0, 80.0, 80.0, 100.0), 0.0);
        assert_eq!(scrolled(0.0, 300.0, 300.0, 100.0), 200.0);
        // Moving inside what is visible does not scroll.
        assert_eq!(scrolled(200.0, 300.0, 250.0, 100.0), 200.0);
        assert_eq!(scrolled(200.0, 300.0, 150.0, 100.0), 150.0);
        assert_eq!(scrolled(200.0, 260.0, 260.0, 100.0), 160.0);
    }
}
