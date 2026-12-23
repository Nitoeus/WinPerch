//! Several lines of typed text: caret, selection, undo, scrolling. On a note the first line is the title and stands
//! out, and lines can begin with a box to tick (see `checks`). For a single line see `input`.

use crate::checks::{self, DONE, OPEN};
use crate::blocks::Blocks;
use crate::gfx::{Color, Gfx, Rect};
use std::ops::Range;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Longest note, in bytes; more is not taken in.
const MOST: usize = 400_000;
/// Longest text of a file.
pub const MOST_PLAIN: usize = 2_000_000;
const MOST_STEPS: usize = 500;
/// Scrolled by one notch of the wheel.
const NOTCH: f32 = 60.0;

/// One change: at `start`, `old` was replaced by `new`.
struct Step {
    start: usize,
    old: String,
    new: String,
    /// Selection before it.
    before: (usize, usize),
}

/// Colours of a drawing.
pub struct Look {
    pub ink: Color,
    /// None: no caret is drawn.
    pub caret: Option<Color>,
    pub marked: Color,
    /// Ground of a ticked box and the tick on it.
    pub ticked: (Color, Color),
}

pub struct Page {
    text: String,
    /// The text of a file: no title and no boxes.
    plain: bool,
    /// Caret, in bytes; always between two letters.
    at: usize,
    /// Other end of the selection; same as `at` if nothing is selected.
    from: usize,
    /// Where going up and down wants to be, in dips.
    goal: Option<f32>,
    /// The hidden part scrolled off the top.
    top: f32,
    /// The caret must come into view.
    follow: bool,
    /// Place in the window it was last drawn at.
    area: Rect,
    blocks: Blocks,
    past: Vec<Step>,
    future: Vec<Step>,
}

impl Page {
    pub fn new(text: &str) -> Self {
        Self { text: text.into(), plain: false, at: text.len(), from: text.len(), goal: None, top: 0.0, follow: true, area: Rect::new(0.0, 0.0, 1.0, 1.0), blocks: Blocks::new(text, false), past: Vec::new(), future: Vec::new() }
    }

    /// The text of a file, seen from its beginning.
    pub fn plain(text: &str) -> Self {
        Self { plain: true, at: 0, from: 0, blocks: Blocks::new(text, true), ..Self::new(text) }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text was changed elsewhere; the caret stays where it can.
    pub fn set(&mut self, text: &str) {
        if self.text != text {
            let near = |i: usize| (0..=i.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
            (self.at, self.from) = (near(self.at), near(self.from));
            self.text = text.into();
            self.blocks = Blocks::new(text, self.plain);
            // Steps no longer fit the text.
            self.past.clear();
            self.future.clear();
        }
    }

    pub fn marked(&self) -> Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.marked()]
    }

    pub fn select_all(&mut self) {
        (self.from, self.at) = (0, self.text.len());
    }

    fn go(&mut self, to: usize, keep: bool) {
        self.at = to;
        if !keep {
            self.from = to;
        }
        self.follow = true;
    }

    fn replace(&mut self, r: Range<usize>, new: &str) -> bool {
        if (r.is_empty() && new.is_empty()) || self.text.len() - r.len() + new.len() > if self.plain { MOST_PLAIN } else { MOST } {
            return false;
        }
        let old = self.text[r.clone()].to_string();
        let before = (self.from, self.at);
        self.splice(r.clone(), new);
        // Letters typed one after another are undone together, word by word.
        let joins = |s: &Step| old.is_empty() && s.old.is_empty() && s.start + s.new.len() == r.start && new.chars().count() == 1 && !new.starts_with(char::is_whitespace) && !s.new.contains('\n');
        match self.past.last_mut().filter(|s| self.future.is_empty() && joins(s)) {
            Some(s) => s.new.push_str(new),
            None => self.past.push(Step { start: r.start, old, new: new.into(), before }),
        }
        if self.past.len() > MOST_STEPS {
            self.past.remove(0);
        }
        self.future.clear();
        self.changed(r.start + new.len());
        true
    }

    fn splice(&mut self, r: Range<usize>, new: &str) {
        self.text.replace_range(r.clone(), new);
        self.blocks.changed(&self.text, r, new.len());
    }

    fn changed(&mut self, caret: usize) {
        self.goal = None;
        self.go(caret, false);
    }

    /// Writes over the selection. False if nothing changed.
    pub fn write(&mut self, new: &str) -> bool {
        let clean: String = new.replace("\r\n", "\n").chars().map(|c| if c == '\r' { '\n' } else { c }).filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        !clean.is_empty() && self.replace(self.marked(), &clean)
    }

    /// A typed letter. On a note `[] ` at the start of a line becomes a box.
    pub fn letter(&mut self, c: char) -> bool {
        let done = self.write(c.encode_utf8(&mut [0; 4]));
        if done && c == ' ' && !self.plain {
            let start = self.line(self.at).start;
            if let Some((indent, mark)) = checks::typed(&self.text[start..self.at]) {
                self.replace(start + indent..self.at, &format!("{mark} "));
            }
        }
        done
    }

    /// The line a place is on, without its end.
    fn line(&self, at: usize) -> Range<usize> {
        let start = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        start..self.text[at..].find('\n').map_or(self.text.len(), |i| at + i)
    }

    /// The box at the start of the line a place is on, with the gap after it.
    fn boxed(&self, at: usize) -> Option<Range<usize>> {
        let line = self.line(at);
        let c = checks::of(&self.text[line.clone()]).filter(|_| !self.plain)?;
        Some(line.start + c.indent..line.start + c.indent + checks::LEN)
    }

    /// Enter: a list of boxes goes on with the next one, and ends on an empty one.
    pub fn new_line(&mut self) -> bool {
        let marked = self.marked();
        let Some(b) = self.boxed(marked.start).filter(|b| marked.start >= b.end) else { return self.write("\n") };
        let line = self.line(marked.start);
        if marked.is_empty() && self.text[b.end..line.end].trim().is_empty() {
            return self.replace(line, "");
        }
        let new = format!("\n{}{OPEN} ", &self.text[line.start..b.start]);
        self.write(&new)
    }

    /// Puts a box before every selected line, or takes them away if all have one.
    pub fn turn_boxes(&mut self) -> bool {
        let marked = self.marked();
        let all = self.line(marked.start).start..self.line(marked.end).end;
        let new = checks::turned(&self.text[all.clone()]);
        let (from, to_end) = (all.start, all.end - self.at);
        if self.plain || !self.replace(all, &new) {
            return false;
        }
        if marked.is_empty() {
            // The caret stays at the same letter.
            let floor = self.boxed(self.at).map_or(from, |b| b.end);
            self.go((self.at - to_end.min(new.len())).max(floor), false);
        } else {
            self.from = from;
        }
        true
    }

    /// Ticks or clears the box at a place in the window. None if there is none.
    pub fn tick(&mut self, g: &mut Gfx, at: (f32, f32)) -> Option<bool> {
        let byte = self.tick_at(g, at)?;
        let (caret, from) = (self.at, self.from);
        let new = if self.text[byte..].starts_with(DONE) { OPEN } else { DONE };
        let did = self.replace(byte..byte + new.len_utf8(), new.encode_utf8(&mut [0; 4]));
        // Both boxes are as long.
        (self.at, self.from, self.follow) = (caret, from, false);
        Some(did)
    }

    /// Where in the text the box at a place in the window is.
    pub fn tick_at(&mut self, g: &mut Gfx, (x, y): (f32, f32)) -> Option<usize> {
        if self.plain || !self.area.has(x, y) {
            return None;
        }
        self.lay(g);
        let (x, y) = (x - self.area.x, y - self.area.y + self.top);
        self.blocks.between(&self.text, y - 4.0, y + 4.0).find_map(|s| s.ticks.iter().find(|t| s.tick(t).inset(-4.0).has(x, y)).map(|t| s.from + t.byte))
    }
    /// Deletes the selection, or a letter or a word next to the caret.
    pub fn erase(&mut self, forward: bool, word: bool) -> bool {
        let mut r = self.marked();
        if r.is_empty()
            && !forward
            && let Some(b) = self.boxed(self.at).filter(|b| b.end == self.at)
        {
            return self.replace(b, "");
        }
        if r.is_empty() {
            let to = match (forward, word) {
                (true, true) => self.next_word(),
                (true, false) => self.after(self.at),
                (false, true) => self.last_word(),
                (false, false) => self.before(self.at),
            };
            r = self.at.min(to)..self.at.max(to);
        }
        self.replace(r, "")
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.past.pop() else { return false };
        self.splice(s.start..s.start + s.new.len(), &s.old);
        self.changed(s.before.1);
        self.from = s.before.0;
        self.future.push(s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.future.pop() else { return false };
        self.splice(s.start..s.start + s.old.len(), &s.new);
        self.changed(s.start + s.new.len());
        self.past.push(s);
        true
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
    }

    fn last_word(&self) -> usize {
        let head = self.text[..self.at].trim_end_matches(is_gap);
        // At the start of a line only the line break goes.
        if self.text[head.len()..self.at].contains('\n') {
            return self.before(self.at);
        }
        head.rfind(is_gap).map_or(0, |i| self.after(i))
    }

    fn next_word(&self) -> usize {
        let rest = &self.text[self.at..];
        if rest.starts_with('\n') {
            return self.at + 1;
        }
        let gap = rest.find(is_gap).unwrap_or(rest.len());
        self.at + rest[gap..].find(|c| c == '\n' || !is_gap(c)).map_or(rest.len(), |n| gap + n)
    }

    /// The word around the caret, without the gaps.
    fn select_word(&mut self) {
        let head = &self.text[..self.at];
        let start = head.rfind(is_gap).map_or(0, |i| self.after(i));
        let end = self.text[self.at..].find(is_gap).map_or(self.text.len(), |i| self.at + i);
        (self.from, self.at) = (start, end);
    }

    /// Lays out what is in sight.
    fn lay(&mut self, g: &mut Gfx) {
        self.blocks.set_width(&self.text, self.area.w);
        self.top = self.blocks.show(g, &self.text, self.top.max(0.0), self.area.h);
    }

    /// Caret position closest to a place in the text, in dips from its top left corner.
    fn near(&mut self, g: &mut Gfx, x: f32, y: f32) -> usize {
        self.blocks.set_width(&self.text, self.area.w);
        self.blocks.near(g, &self.text, x, y)
    }

    fn caret(&mut self, g: &mut Gfx) -> Rect {
        self.blocks.set_width(&self.text, self.area.w);
        self.blocks.caret(g, &self.text, self.at)
    }
    /// Moves the caret; with `shift` it selects. False if the key is not one of these.
    pub fn key(&mut self, g: &mut Gfx, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let marked = self.marked();
        let to = match key {
            VK_LEFT if !shift && !marked.is_empty() => marked.start,
            VK_RIGHT if !shift && !marked.is_empty() => marked.end,
            VK_LEFT if ctrl => self.last_word(),
            VK_RIGHT if ctrl => self.next_word(),
            VK_LEFT => self.before(self.at),
            VK_RIGHT => self.after(self.at),
            VK_HOME if ctrl => 0,
            VK_END if ctrl => self.text.len(),
            VK_HOME | VK_END => {
                let c = self.caret(g);
                self.near(g, if key == VK_HOME { 0.0 } else { 1e6 }, c.y + c.h / 2.0)
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT => {
                let c = self.caret(g);
                let x = *self.goal.get_or_insert(c.x);
                let by = if matches!(key, VK_PRIOR | VK_NEXT) { self.area.h - c.h } else { 0.0 };
                let to = if matches!(key, VK_UP | VK_PRIOR) { c.y - by - 2.0 } else { c.y + c.h + by + 2.0 };
                let to = if to < 0.0 { 0 } else { self.near(g, x, to) };
                self.go(to, shift);
                return true;
            }
            _ => return false,
        };
        self.goal = None;
        self.go(to, shift);
        true
    }

    /// Click at a place in the window; `keep`: selects up to there.
    pub fn click(&mut self, g: &mut Gfx, (x, y): (f32, f32), keep: bool) {
        let to = self.near(g, x - self.area.x, y - self.area.y + self.top);
        self.goal = None;
        self.go(to, keep);
    }

    pub fn click_twice(&mut self, g: &mut Gfx, at: (f32, f32)) {
        self.click(g, at, false);
        self.select_word();
    }

    /// Wheel; `up` in notches.
    pub fn scroll(&mut self, up: f32) {
        self.top -= up * NOTCH;
        self.follow = false;
    }

    pub fn draw(&mut self, g: &mut Gfx, area: Rect, look: &Look) {
        self.area = area;
        if self.follow {
            let c = self.caret(g);
            self.top = self.top.min(c.y).max(c.y + c.h - area.h);
        }
        self.top = self.top.min(self.blocks.height() - area.h);
        self.lay(g);
        // Laying out may have corrected the height.
        let hidden = (self.blocks.height() - area.h).max(0.0);
        self.top = self.top.clamp(0.0, hidden);
        self.lay(g);
        let c = self.caret(g);
        let marked = self.marked();
        // Room for the caret at the very edge.
        g.push_soft(Rect::new(area.x - 2.0, area.y, area.w + 4.0, area.h), if self.top > 1.0 { 10.0 } else { 0.0 }, if self.top < hidden - 1.0 { 10.0 } else { 0.0 });
        let y = area.y - self.top;
        for s in self.blocks.between(&self.text, self.top, self.top + area.h) {
            if !marked.is_empty() {
                for r in s.places(&marked) {
                    // A selected line break shows too.
                    g.fill(Rect::new(area.x + r.x, y + r.y, r.w.max(5.0), r.h), 2.0, look.marked);
                }
            }
            g.draw_layout(s.layout, area.x, y + s.y, look.ink, (&s.done(), look.ink.a(look.ink.3 * 0.5)));
            for t in s.ticks {
                let r = s.tick(t);
                let r = Rect::new(area.x + r.x, y + r.y, r.w, r.h);
                if t.done {
                    g.fill(r, 4.0, look.ticked.0);
                    g.icon('\u{E73E}', r, 95, look.ticked.1);
                } else {
                    g.stroke(r, 4.0, 1.3, look.ink.a(0.55));
                }
            }
        }
        if let Some(color) = look.caret {
            g.fill(Rect::new(area.x + c.x - 0.75, y + c.y + 1.0, 1.5, c.h - 2.0), 0.7, color);
        }
        g.pop_clip();
        if hidden > 0.0 {
            let k = area.h / self.blocks.height();
            // Seen and grabbed even in a very long file.
            let h = (area.h * k).max(18.0);
            g.fill(Rect::new(area.x + area.w + 5.0, area.y + (area.h - h) * self.top / hidden, 3.0, h), 1.5, look.ink.a(0.25));
        }
    }
}
fn is_gap(c: char) -> bool {
    c.is_whitespace() || (c.is_ascii_punctuation() && c != '_' && c != '\'')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_caret(text: &str) -> Page {
        let at = text.find('|').unwrap();
        let mut p = Page::new(&text.replace('|', ""));
        (p.at, p.from) = (at, at);
        p
    }

    fn shown(p: &Page) -> String {
        format!("{}|{}", &p.text[..p.at], &p.text[p.at..])
    }

    #[test]
    fn typing_is_undone_word_by_word() {
        let mut p = Page::new("");
        "bir iki".chars().for_each(|c| assert!(p.write(&c.to_string())));
        assert!(p.write("\r\nüç\u{8}") && p.text() == "bir iki\nüç");
        p.undo();
        assert_eq!(p.text(), "bir iki");
        p.undo();
        assert_eq!(p.text(), "bir");
        p.redo();
        p.redo();
        assert_eq!(shown(&p), "bir iki\nüç|");
        assert!(!p.redo());
        // Writing over a selection comes back with one step, selected again.
        p.select_all();
        p.write("x");
        assert_eq!(p.text(), "x");
        p.undo();
        assert_eq!((p.text(), p.selected()), ("bir iki\nüç", "bir iki\nüç"));
        while p.undo() {}
        assert_eq!(p.text(), "");
    }

    #[test]
    fn words_and_letters_are_deleted_on_the_right_side() {
        let mut p = with_caret("bir iki| üç\ndört");
        p.erase(false, true);
        assert_eq!(shown(&p), "bir | üç\ndört");
        p.erase(true, true);
        assert_eq!(shown(&p), "bir |üç\ndört");
        p.erase(true, false);
        p.erase(true, true);
        assert_eq!(shown(&p), "bir |\ndört");
        p.erase(true, true);
        assert_eq!(shown(&p), "bir |dört");
        let mut p = with_caret("a\n|b");
        p.erase(false, true);
        assert_eq!(shown(&p), "a|b");
        let mut p = with_caret("|");
        assert!(!p.erase(false, false) && !p.erase(true, true) && !p.undo());
    }

    #[test]
    fn a_list_of_boxes_is_written_with_the_keyboard() {
        let mut p = with_caret("Liste\n|");
        "[] süt".chars().for_each(|c| assert!(p.letter(c)));
        assert_eq!(shown(&p), "Liste\n☐ süt|");
        p.new_line();
        p.write("ekmek");
        assert_eq!(shown(&p), "Liste\n☐ süt\n☐ ekmek|");
        // Enter on an empty one ends the list; a second Enter is an ordinary one.
        p.new_line();
        p.new_line();
        assert_eq!(shown(&p), "Liste\n☐ süt\n☐ ekmek\n|");
        p.new_line();
        assert_eq!(shown(&p), "Liste\n☐ süt\n☐ ekmek\n\n|");
        // The box goes with one press and what was typed comes back.
        let mut p = with_caret("  ☑ |süt");
        p.erase(false, false);
        assert_eq!(shown(&p), "  |süt");
        let mut p = with_caret("[]|");
        p.letter(' ');
        p.undo();
        assert_eq!(p.text(), "[] ");
        // In the middle of a line and in a file they are only letters.
        let mut p = with_caret("a []|");
        p.letter(' ');
        assert_eq!(p.text(), "a [] ");
        let mut p = Page::plain("");
        "[] ".chars().for_each(|c| _ = p.letter(c));
        p.new_line();
        assert_eq!(shown(&p), "[] \n|");
    }

    #[test]
    fn boxes_come_and_go_for_all_selected_lines() {
        let mut p = with_caret("bir\nik|i");
        assert!(p.turn_boxes());
        assert_eq!(shown(&p), "bir\n☐ ik|i");
        p.turn_boxes();
        assert_eq!(shown(&p), "bir\nik|i");
        p.select_all();
        p.turn_boxes();
        assert_eq!((p.text(), p.selected()), ("☐ bir\n☐ iki", "☐ bir\n☐ iki"));
        p.undo();
        assert_eq!((p.text(), p.selected()), ("bir\niki", "bir\niki"));
        let mut p = with_caret("|");
        p.turn_boxes();
        assert_eq!(shown(&p), "☐ |");
        p.turn_boxes();
        assert_eq!(shown(&p), "|");
    }

    #[test]
    fn a_change_from_elsewhere_keeps_the_caret_inside() {
        let mut p = Page::new("uzun bir yazı");
        p.set("şş");
        assert_eq!((p.at, p.from), (4, 4));
        p.at = 3.min(p.text.len());
        p.set("ab");
        assert!(p.at <= 2 && !p.undo());
    }
}
